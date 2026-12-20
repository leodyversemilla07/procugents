use laravel::{Application, foundation::ApplicationBuilder, inertia, prelude::ToSpan};

use crate::{analysis, http, protocols, routes};

laravel::db::migrations!(fn migrations = "database/migrations");

struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}

struct CrawlInterval(Option<u32>);

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_config(|config, env| {
            // Keep existing deployments working while accepting Laravel's standard settings.
            if let Some(address) = env.get::<String>("LISTEN_ADDR")
                && let Some((host, port)) = address.rsplit_once(':')
                && let Ok(port) = port.parse()
            {
                if env.get::<String>("SERVER_HOST").is_none() {
                    config.server.host = host.trim_start_matches('[').trim_end_matches(']').into();
                }
                if env.get::<u16>("SERVER_PORT").is_none() {
                    config.server.port = port;
                }
            }
            config.set(CrawlInterval(env.get("CRAWL_INTERVAL_MINUTES")));
        })
        .with_migrations(migrations())
        .with_ticks(|ticks, config| {
            if let Some(minutes) = config
                .section::<CrawlInterval>()
                .0
                .filter(|minutes| (1..=525600).contains(minutes))
            {
                ticks
                    .every(i64::from(minutes).minutes(), async || {
                        analysis::scan(None).await.map(|_| ())
                    })
                    .name("philgeps-crawl")
                    .when(|host| host.is_server());
            }
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(protocols::routes)
                .routes(|route| {
                    route.get("/ws/alerts", http::alerts_socket::subscribe);
                });
        })
        .with_middleware(|middleware, _| {
            middleware.prepend(http::middleware::protect::protect);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}
