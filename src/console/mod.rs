mod mcp;

use laravel::{config::Config, prelude::ToSpan, task::Ticks};

use crate::{analysis, config::CrawlInterval};

pub fn ticks(ticks: &mut Ticks, config: &Config) {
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
}
