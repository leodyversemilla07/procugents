use axum::{
    Json,
    extract::{Path, Query},
};
use serde_json::Value;

use crate::{
    analysis,
    dashboard::{self, Filter},
    rules::Contract,
};

pub async fn index(Query(filters): Query<Filter>) -> laravel::Result<Json<Value>> {
    Ok(Json(dashboard::analyses(filters).await?))
}

pub async fn show(Path(id): Path<i32>) -> laravel::Result<Json<Value>> {
    Ok(Json(dashboard::detail(id).await?))
}

pub async fn store(Json(contract): Json<Contract>) -> laravel::Result<Json<Value>> {
    Ok(Json(analysis::analyze(contract).await?))
}
