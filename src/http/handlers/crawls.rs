use axum::{Json, extract::Query};
use serde::Deserialize;
use serde_json::Value;

use crate::analysis;

#[derive(Deserialize)]
pub struct Crawl {
    agency: Option<String>,
}

pub async fn store(Query(crawl): Query<Crawl>) -> laravel::Result<Json<Value>> {
    Ok(Json(analysis::scan(crawl.agency).await?))
}
