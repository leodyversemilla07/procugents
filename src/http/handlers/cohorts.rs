use axum::{Json, extract::Query};
use serde_json::Value;

use crate::dashboard::{self, Filter};

pub async fn index(Query(filters): Query<Filter>) -> laravel::Result<Json<Value>> {
    Ok(Json(dashboard::cohorts(filters).await?))
}
