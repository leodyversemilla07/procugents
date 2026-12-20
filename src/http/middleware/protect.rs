use axum::http::Method;
use base64::{Engine, engine::general_purpose::STANDARD};
use laravel::http::{IntoResponse, Json, Next, Request, Response, StatusCode, middleware};
use serde_json::json;
use std::{
    collections::HashMap,
    env,
    net::IpAddr,
    sync::{LazyLock, Mutex},
    time::Instant,
};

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

#[middleware]
pub async fn protect(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if matches!(
        path,
        "/api/health" | "/favicon.ico" | "/logo.png" | "/logo.svg"
    ) || path.starts_with("/build/")
    {
        return next.run(req).await;
    }
    let window = env::var("RATE_LIMIT_WINDOW_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    if !allowed(req.ip(), window) {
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
        let valid_header = req.header("x-api-key") == Some(key.as_str());
        let valid_basic = req.header("authorization") == Some(basic.as_str());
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
            && (req.method() != Method::GET || path == "/ws/alerts")
            && let Some(origin) = req.header("origin")
        {
            let expected = env::var("APP_URL").unwrap_or_else(|_| "http://localhost:8000".into());
            if origin != expected.trim_end_matches('/') {
                return StatusCode::FORBIDDEN.into_response();
            }
        }
    }
    next.run(req).await
}
