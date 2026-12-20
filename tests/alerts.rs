use laravel::{db, testing::prelude::*};

#[laravel::test]
async fn a_pending_alert_can_be_resolved_and_filtered_by_status(
    app: Application,
) -> laravel::Result<()> {
    let id = db::query!(
        "INSERT INTO alerts (title, contract_id, severity, status)
        VALUES ('Price review', 'TEST-100', 'high', 'pending') RETURNING id"
    )
    .scalar::<i32>()
    .await?
    .or_abort(500)?;

    app.get("/api/alerts?status=pending&contract_id=TEST-100")
        .await
        .assert_ok()
        .assert_json_path("total", 1)
        .assert_json_path("items.0.id", id);

    app.patch(format!("/api/alerts/{id}"))
        .json(
            json!({"resolution_notes": "Reviewed", "false_positive": true, "fp_category": "other"}),
        )
        .await
        .assert_ok()
        .assert_json_path("status", "resolved")
        .assert_json_path("false_positive", true);

    app.get("/api/alerts?status=pending&contract_id=TEST-100")
        .await
        .assert_ok()
        .assert_json_path("total", 0);

    app.assert_database_has(
        "alerts",
        json!({"id": id, "status": "resolved", "resolution_notes": "Reviewed", "fp_category": "other"}),
    )
    .await;
    Ok(())
}
