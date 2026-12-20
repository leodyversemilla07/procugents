use laravel::prelude::Json;
use serde_json::Value;

use crate::dashboard;

pub async fn show() -> laravel::Result<Json<Value>> {
    Ok(Json(dashboard::stats().await?))
}
