use axum::{
    Json,
    extract::{Path, Query},
};
use serde_json::Value;

use crate::dashboard::{self, Filter, Resolution};

pub async fn index(Query(filters): Query<Filter>) -> laravel::Result<Json<Value>> {
    Ok(Json(dashboard::alerts(filters).await?))
}

pub async fn update(
    Path(id): Path<i32>,
    Json(resolution): Json<Resolution>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(dashboard::resolve(id, resolution).await?))
}
