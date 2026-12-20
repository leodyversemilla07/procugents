use laravel::{db, testing::prelude::*};

const AGENCY_CRAWL: &str = "/api/crawl?agency=DICT";
const NOTICE_ID: &str = "NBCC-2024-0456";

#[laravel::test]
async fn repeat_crawls_skip_unchanged_notices_but_manual_analysis_still_runs(app: Application) {
    app.post(AGENCY_CRAWL)
        .await
        .assert_ok()
        .assert_json_path("total_analyzed", 1)
        .assert_json_path("total_unchanged", 0)
        .assert_json_path("demo", true)
        .assert_json_path("coverage", serde_json::Value::Null)
        .assert_json_path("results.0.contract_id", NOTICE_ID);

    app.post(AGENCY_CRAWL)
        .await
        .assert_ok()
        .assert_json_path("total_analyzed", 0)
        .assert_json_path("total_unchanged", 1)
        .assert_json_path("results", json!([]));
    app.assert_database_count("procurement_analysis", 1).await;

    app.post("/api/analyze")
        .json(json!({"contract_id":NOTICE_ID,"contract_description":"Manual review","contract_amount":1_425_000}))
        .await
        .assert_ok();
    app.post(AGENCY_CRAWL)
        .await
        .assert_ok()
        .assert_json_path("total_analyzed", 0)
        .assert_json_path("total_unchanged", 1);
    app.assert_database_count("procurement_analysis", 2).await;
}

#[laravel::test]
async fn a_notice_that_changed_since_the_last_scan_is_analyzed_again(
    app: Application,
) -> laravel::Result<()> {
    let previous_notice =
        json!({"notice_id": NOTICE_ID, "title": "Earlier listing", "abc_amount": 1_000_000});
    db::query!(
        "INSERT INTO crawl_notice_snapshots (source, contract_id, snapshot)
        VALUES ('mock', {NOTICE_ID}, {previous_notice}::jsonb)"
    )
    .insert()
    .await?;

    app.post(AGENCY_CRAWL)
        .await
        .assert_ok()
        .assert_json_path("total_analyzed", 1)
        .assert_json_path("total_unchanged", 0)
        .assert_json_path("results.0.contract_amount", 1_425_000.0);

    app.post(AGENCY_CRAWL)
        .await
        .assert_ok()
        .assert_json_path("total_analyzed", 0)
        .assert_json_path("total_unchanged", 1);
    app.assert_database_count("procurement_analysis", 1).await;
    Ok(())
}
