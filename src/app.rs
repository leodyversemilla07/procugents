use laravel::{Application, foundation::ApplicationBuilder, inertia};

use crate::{
    config, console,
    http::middleware::{HandleInertiaRequests, protect},
    routes,
};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_config(config::configure)
        .with_migrations(migrations())
        .with_ticks(console::ticks)
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(routes::integrations::routes);
        })
        .with_middleware(|middleware, _| {
            middleware.prepend(protect::protect);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}
