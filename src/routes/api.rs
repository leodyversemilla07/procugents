use laravel::prelude::{Json, Router};
use serde_json::json;

use crate::{analysis, dashboard};

pub fn routes(api: &mut Router) {
    api.get("/health", async || Json(json!({"status":"ok"})));
    api.get("/stats", dashboard::stats);
    api.get("/analyses", dashboard::analyses);
    api.get("/analyses/{id}", dashboard::detail);
    api.get("/alerts", dashboard::alerts);
    api.patch("/alerts/{id}", dashboard::resolve);
    api.get("/analytics/cohorts", dashboard::cohorts);
    api.post("/analyze", analysis::analyze);
    api.post("/crawl", analysis::crawl);
}
