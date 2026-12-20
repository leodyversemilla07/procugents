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
            ("PHILGEPS_LIVE", "false"),
            ("REDIS_URL", ""),
            ("EXA_API_KEY", ""),
            ("OPENCODE_API_KEY", ""),
            ("NVIDIA_API_KEY", ""),
            ("OPENAI_API_KEY", ""),
            ("ANTHROPIC_API_KEY", ""),
        ])
        .refresh_database()
}
