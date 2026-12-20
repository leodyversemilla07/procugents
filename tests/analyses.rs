use laravel::testing::prelude::*;

#[laravel::test]
async fn only_an_identified_svp_above_the_general_ceiling_persists_an_svp_alert(app: Application) {
    for (id, mode, status) in [
        (
            "SVP-EXAMPLE",
            Some("Small Value Procurement"),
            "above_general_ceiling",
        ),
        ("PUBLIC-EXAMPLE", Some("Public Bidding"), "not_applicable"),
        ("MISSING-EXAMPLE", None, "not_assessed"),
        ("UNKNOWN-EXAMPLE", Some("unmapped mode"), "not_assessed"),
    ] {
        let mut input = json!({
            "contract_id": id,
            "contract_description": "Office chairs",
            "contract_amount": 1_500_000,
            "market_price": 1_500_000,
            "procurement_law": "ra_12009",
            "abc_amount": "2000000.01"
        });
        if let Some(method) = mode {
            input["procurement_type"] = json!(method);
        }
        let alerted = id == "SVP-EXAMPLE";
        let response = app.post("/api/analyze").json(input).await;
        response
            .assert_ok()
            .assert_json_path("legal_findings.status", status)
            .assert_json_path("alert_triggered", alerted);
        let data = response.json();
        let analysis_id = data["id"].as_i64().expect("saved analysis ID");
        let saved = app.get(format!("/api/analyses/{analysis_id}")).await;
        saved
            .assert_ok()
            .assert_json_path("legal_findings.status", status)
            .assert_json_path("alert_triggered", alerted);
        let alerts = app.get(format!("/api/alerts?contract_id={id}")).await;
        alerts
            .assert_ok()
            .assert_json_path("total", i32::from(alerted));
        if alerted {
            saved.assert_json_path("all_flags.0.flag", "svp_over_threshold");
            alerts.assert_json_path("items.0.title", "svp_over_threshold");
        } else {
            saved.assert_json_path("all_flags", json!([]));
        }
    }
}
