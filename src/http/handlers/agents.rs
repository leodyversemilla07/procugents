use axum::{
    Json,
    extract::Path,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::Value;

use crate::protocols;

pub async fn card() -> Json<Value> {
    Json(protocols::card())
}

pub async fn a2a(Json(body): Json<Value>) -> Response {
    rpc_response(protocols::rpc(body, false).await)
}

pub async fn mcp(Json(body): Json<Value>) -> Response {
    rpc_response(protocols::rpc(body, true).await)
}

fn rpc_response(body: Option<Value>) -> Response {
    match body {
        Some(body) => Json(body).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

pub async fn task(Path(key): Path<String>) -> laravel::Result<Response> {
    let task =
        protocols::task(key.trim_end_matches(":subscribe")).map_err(|_| laravel::abort(404))?;
    if key.ends_with(":subscribe") {
        return Ok((
            [("content-type", "text/event-stream")],
            format!("event: status-update\ndata: {task}\n\n"),
        )
            .into_response());
    }
    Ok(Json(task).into_response())
}

pub async fn cancel_task(Path(key): Path<String>) -> laravel::Error {
    if let Some(id) = key.strip_suffix(":cancel")
        && protocols::task(id).is_ok()
    {
        laravel::abort(409)
    } else {
        laravel::abort(404)
    }
}
