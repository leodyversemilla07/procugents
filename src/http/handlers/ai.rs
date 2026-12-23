use axum::Json;
use laravel::ai::Agent;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ai::agents::AnalystAgent;

/// Input for the AI analysis endpoint.
#[derive(Deserialize)]
pub struct AnalyzeRequest {
    /// The text to analyze.
    pub text: String,
}

/// Output of the AI analysis endpoint.
#[derive(Serialize)]
pub struct AnalyzeResponse {
    /// The agent's reply.
    pub text: String,
    /// The provider that answered.
    pub provider: String,
    /// The model that answered.
    pub model: String,
}

pub async fn analyze(Json(request): Json<AnalyzeRequest>) -> laravel::Result<Json<Value>> {
    let response = AnalystAgent.prompt(request.text).await?;

    Ok(Json(serde_json::to_value(&AnalyzeResponse {
        text: response.output,
        provider: response.provider,
        model: response.model,
    })?))
}
