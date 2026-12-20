pub mod services;

use laravel::config::{Config, Env};

pub struct CrawlInterval(pub Option<u32>);

pub fn configure(config: &mut Config, env: &Env) {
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
}
