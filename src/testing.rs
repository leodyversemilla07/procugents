use laravel::{Application, foundation::ApplicationBuilder};

pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "postgres"),
            ("CRAWL_INTERVAL_MINUTES", ""),
        ])
        .refresh_database()
}
