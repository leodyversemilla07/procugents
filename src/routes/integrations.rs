use laravel::prelude::Router;

use crate::http::handlers::{agents, alerts_socket};

pub fn routes(route: &mut Router) {
    route.get("/a2a/card", agents::card);
    route.post("/a2a/jsonrpc", agents::a2a);
    route.post("/mcp", agents::mcp);
    route.get("/a2a/tasks/{key}", agents::task);
    route.post("/a2a/tasks/{key}", agents::cancel_task);
    route.get("/docs", async || include_str!("../../README.md"));
    route.get("/ws/alerts", alerts_socket::subscribe);
}
