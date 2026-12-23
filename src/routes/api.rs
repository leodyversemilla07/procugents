use laravel::prelude::{Json, Router};
use serde_json::json;

use crate::http::handlers::{ai, alerts, analyses, cohorts, crawls, stats};

pub fn routes(api: &mut Router) {
    api.get("/health", async || Json(json!({"status":"ok"})));
    api.get("/stats", stats::show);
    api.get("/analyses", analyses::index);
    api.get("/analyses/{id}", analyses::show);
    api.get("/alerts", alerts::index);
    api.patch("/alerts/{id}", alerts::update);
    api.get("/analytics/cohorts", cohorts::index);
    api.post("/analyze", analyses::store);
    api.post("/crawl", crawls::store);
    api.post("/ai/analyze", ai::analyze);
}
