use laravel::testing::prelude::*;

#[laravel::test]
async fn health_reports_that_the_service_is_running(app: Application) {
    app.get("/api/health")
        .await
        .assert_ok()
        .assert_exact_json(json!({"status": "ok"}));
}

#[laravel::test]
async fn analysis_requires_a_contract_id(app: Application) {
    app.post("/api/analyze")
        .json(json!({"contract_description": "Printer paper", "contract_amount": 1000}))
        .await
        .assert_status(422);
}

#[laravel::test]
async fn mcp_lists_the_procurement_analysis_tool(app: Application) {
    app.post("/mcp")
        .json(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .await
        .assert_ok()
        .assert_json_path("id", 1)
        .assert_json_path_where("result.tools", |tools: Vec<serde_json::Value>| {
            tools
                .iter()
                .any(|tool| tool["name"] == "analyze_procurement")
        });
}
