#![recursion_limit = "256"]
mod analysis;
mod dashboard;
mod protocols;
mod rules;
mod sources;
mod tools;
use axum::{
    Json, Router,
    extract::{ConnectInfo, Request, WebSocketUpgrade, ws::Message},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use laravel::{
    Application,
    inertia::{self, props},
    prelude::Params,
};
use serde_json::json;
use std::{
    collections::HashMap,
    env,
    net::{IpAddr, SocketAddr},
    process::ExitCode,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tower_http::services::{ServeDir, ServeFile};

laravel::db::migrations!(fn migrations = "database/migrations");
struct Inertia;
impl inertia::Middleware for Inertia {
    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
fn configure() -> laravel::foundation::ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_routing(|r, _| {
            r.web(|web| {
                web.get("/", async || {
                    inertia::render("Dashboard", props! { demo => !sources::live() })
                });
                web.get("/alerts", async || inertia::render("Alerts", props! {}));
                web.get("/analytics", async || {
                    inertia::render("Analytics", props! {})
                });
                web.get("/contracts/{id}", async |Params(id): Params<i32>| {
                    inertia::render("Contract", props! {id => id.to_string()})
                });
            })
            .api(|api| {
                api.get("/health", async || Json(json!({"status":"ok"})));
                api.get("/stats", dashboard::stats);
                api.get("/analyses", dashboard::analyses);
                api.get("/analyses/{id}", dashboard::detail);
                api.get("/alerts", dashboard::alerts);
                api.patch("/alerts/{id}", dashboard::resolve);
                api.get("/analytics/cohorts", dashboard::cohorts);
                api.post("/analyze", analysis::analyze);
                api.post("/crawl", analysis::crawl);
            })
            .routes(protocols::routes);
        })
        .with_middleware(|m, _| {
            m.web(|web| {
                web.append(inertia::middleware(Inertia));
            });
        })
}

async fn socket(ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(|mut socket|async move{
 let mut events=analysis::EVENTS.subscribe();
 loop{tokio::select!{
 event=events.recv()=>match event{
 Ok(data)=>if socket.send(Message::Text(data.into())).await.is_err(){break},
 Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>continue,
 Err(_)=>break,
 },
 incoming=socket.recv()=>if !matches!(incoming,Some(Ok(Message::Ping(_)|Message::Pong(_)|Message::Text(_)|Message::Binary(_)))){break},
 }}
 })
}

type Counters = HashMap<IpAddr, (Instant, u32)>;
static LIMITS: LazyLock<Mutex<Counters>> = LazyLock::new(Default::default);
fn allowed(ip: IpAddr, window: u64) -> bool {
    let max = env::var("RATE_LIMIT_REQUESTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let mut limits = LIMITS.lock().unwrap();
    limits.retain(|_, (ts, _)| ts.elapsed().as_secs() < window);
    let (_, count) = limits.entry(ip).or_insert_with(|| (Instant::now(), 0));
    if *count >= max {
        return false;
    }
    *count += 1;
    true
}

async fn protect(ConnectInfo(addr): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if path == "/api/health" {
        return next.run(req).await;
    }
    let window = env::var("RATE_LIMIT_WINDOW_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    if !allowed(addr.ip(), window) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [("retry-after", window.to_string())],
            Json(json!({"detail":"Too many requests","retry_after_seconds":window})),
        )
            .into_response();
    }
    if let Ok(key) = env::var("API_KEY")
        && !key.is_empty()
    {
        let basic = format!("Basic {}", STANDARD.encode(format!("procugents:{key}")));
        let valid_header = req
            .headers()
            .get("x-api-key")
            .is_some_and(|v| v == key.as_str());
        let valid_basic = req
            .headers()
            .get("authorization")
            .is_some_and(|v| v == basic.as_str());
        let valid_ws = path == "/ws/alerts"
            && req
                .uri()
                .query()
                .is_some_and(|q| q == format!("token={key}"));
        if !valid_header && !valid_basic && !valid_ws {
            return (
                StatusCode::UNAUTHORIZED,
                [("www-authenticate", "Basic realm=\"ProcuGents\"")],
                Json(json!({"detail":"Missing or invalid API key"})),
            )
                .into_response();
        }
        if !valid_header
            && (req.method() != axum::http::Method::GET || path == "/ws/alerts")
            && let Some(origin) = req.headers().get("origin")
        {
            let expected = env::var("APP_URL").unwrap_or_else(|_| "http://localhost:8000".into());
            if origin != expected.trim_end_matches('/') {
                return StatusCode::FORBIDDEN.into_response();
            }
        }
    }
    next.run(req).await
}

async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let app = configure().create();
    app.boot().await.map_err(|e| e.to_string())?;
    if env::args().nth(1).as_deref() == Some("mcp:stdio") {
        return Ok(protocols::stdio(app).await?);
    }
    if let Some(minutes) = env::var("CRAWL_INTERVAL_MINUTES")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|m| *m > 0 && *m <= 525600)
    {
        let scheduler = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(minutes * 60)).await;
                scheduler
                    .scope(async || {
                        if let Err(err) = analysis::scan(None).await {
                            eprintln!("Scheduled scan failed: {err}");
                        }
                    })
                    .await;
            }
        });
    }
    let router = Router::new()
        .route("/ws/alerts", get(socket))
        .fallback_service(app.into_router())
        .layer(middleware::from_fn(protect))
        .nest_service("/build", ServeDir::new("public/build"))
        .route_service("/logo.png", ServeFile::new("public/logo.png"));
    let listener = tokio::net::TcpListener::bind(
        env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:8000".into()),
    )
    .await?;
    println!("ProcuGents listening on {}", listener.local_addr()?);
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
fn main() -> ExitCode {
    if env::args().len() > 1 && env::args().nth(1).as_deref() != Some("mcp:stdio") {
        return configure().run();
    }
    match tokio::runtime::Runtime::new().unwrap().block_on(serve()) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
