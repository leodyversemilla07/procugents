use crate::{
    rules::{self, Contract, ProcurementContext},
    sources,
};
use laravel::{OrAbort, Result, db};
use serde_json::{Value, json};
use std::sync::LazyLock;
use tokio::sync::broadcast;
pub static EVENTS: LazyLock<broadcast::Sender<String>> =
    LazyLock::new(|| broadcast::channel(256).0);

pub async fn analyze(c: Contract) -> Result<Value> {
    let notice = sources::notice(&c.contract_id)
        .await
        .unwrap_or_else(|| json!({"source":"unavailable"}));
    run(c, notice).await
}

pub async fn run(c: Contract, notice: Value) -> Result<Value> {
    evaluate(c, notice, true).await
}
pub async fn evaluate(c: Contract, notice: Value, save: bool) -> Result<Value> {
    let result = findings(&c, notice).await?;
    if !save {
        return Ok(result);
    }
    persist(&c, result, None).await?.or_abort(500)
}

async fn findings(c: &Contract, notice: Value) -> Result<Value> {
    if c.contract_id.trim().is_empty()
        || c.contract_id.chars().count() > 100
        || c.contract_description.trim().is_empty()
        || c.contract_amount < 0.
        || c.agency.chars().count() > 200
        || c.bidders.len() > 500
        || c.source.chars().count() > 50
        || c.svp_category.chars().count() > 50
    {
        return Err(laravel::abort(422));
    }
    let (price, llm) = tokio::join!(sources::market(c), sources::llm(c));
    Ok(rules::evaluate(c, price, llm, notice))
}

async fn persist(
    c: &Contract,
    mut result: Value,
    crawl_snapshot: Option<Value>,
) -> Result<Option<Value>> {
    let mut record = result.clone();
    record["alert_triggered"] = json!(i32::from(result["alert_triggered"] == true));
    // Claim the changed snapshot in the same statement that writes its analysis and alerts.
    let row=db::query!("WITH r AS (SELECT * FROM jsonb_populate_record(NULL::procurement_analysis,{record}::jsonb)),
 claimed AS (INSERT INTO crawl_notice_snapshots (source, contract_id, snapshot)
 SELECT source, contract_id, {crawl_snapshot}::jsonb FROM r WHERE {crawl_snapshot}::jsonb IS NOT NULL
 ON CONFLICT (source, contract_id) DO UPDATE SET snapshot = EXCLUDED.snapshot
 WHERE crawl_notice_snapshots.snapshot IS DISTINCT FROM EXCLUDED.snapshot
 RETURNING 1),
 saved AS (INSERT INTO procurement_analysis
 (contract_id,contract_description,contract_amount,agency,source,svp_category,status,
 legal_findings,price_findings,scraping_results,llm_analysis,anomalies,alerts_created,
 bid_findings,bid_flags,bid_risk_score,doc_findings,doc_flags,doc_risk_score,
 final_risk_score,all_flags,all_citations,alert_triggered,alert_report,created_at,updated_at)
 SELECT contract_id,contract_description,contract_amount,agency,source,svp_category,status,
 legal_findings,price_findings,scraping_results,llm_analysis,anomalies,alerts_created,
 bid_findings,bid_flags,bid_risk_score,doc_findings,doc_flags,doc_risk_score,
 final_risk_score,all_flags,all_citations,alert_triggered,alert_report,now() AT TIME ZONE 'UTC',now() AT TIME ZONE 'UTC' FROM r
 WHERE {crawl_snapshot}::jsonb IS NULL OR EXISTS (SELECT 1 FROM claimed)
 RETURNING id,contract_id,alerts_created,created_at),
 emitted AS (INSERT INTO alerts (title,description,level,severity,contract_id,status,false_positive,created_at)
 SELECT item->>'title',item->>'description','high','high',contract_id,'pending',0,created_at
 FROM saved CROSS JOIN LATERAL jsonb_array_elements(alerts_created) item)
 SELECT id FROM saved").insert_returning().await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id: i32 = row.try_get("id")?;
    result["id"] = json!(id);
    if result["alert_triggered"] == true {
        let event = json!({"channel":"dashboard:updates","event":{"kind":"alert_triggered","contract_id":c.contract_id,"description":c.contract_description,"agency":c.agency,"final_risk_score":result["final_risk_score"]}});
        let _ = EVENTS.send(event.to_string());
    }
    Ok(Some(result))
}

pub async fn scan(agency: Option<String>) -> Result<Value> {
    let (notices, coverage) = sources::notice_batch().await?;
    let mut results = vec![];
    let mut anomalies = 0;
    let mut unchanged = 0;
    let filter = agency.unwrap_or_default().to_lowercase();
    for n in notices {
        let agency = n["agency"].as_str().unwrap_or_default();
        if !agency.to_lowercase().contains(&filter) {
            continue;
        }
        let Some(amount) = n["contract_amount"]
            .as_f64()
            .or_else(|| n["abc_amount"].as_f64())
        else {
            continue;
        };
        let c = Contract {
            contract_id: n["contract_id"]
                .as_str()
                .or_else(|| n["notice_id"].as_str())
                .unwrap_or_default()
                .into(),
            contract_description: n["title"].as_str().unwrap_or_default().into(),
            contract_amount: amount,
            agency: agency.into(),
            source: n["source"].as_str().unwrap_or("mock").into(),
            procurement: ProcurementContext {
                procurement_type: n["procurement_method"].as_str().unwrap_or_default().into(),
                abc_amount: n
                    .get("abc_amount")
                    .and_then(|abc| serde_json::from_value(abc.clone()).ok()),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut snapshot = n.clone();
        if let Some(fields) = snapshot.as_object_mut() {
            fields.remove("source_url");
        }
        if is_unchanged(&c, &snapshot).await? {
            unchanged += 1;
            continue;
        }
        let result = findings(&c, n).await?;
        let Some(result) = persist(&c, result, Some(snapshot)).await? else {
            unchanged += 1;
            continue;
        };
        anomalies += result["anomalies"].as_array().map_or(0, Vec::len);
        results.push(result);
    }
    Ok(json!({
        "demo": coverage.is_none(),
        "total_analyzed": results.len(),
        "total_unchanged": unchanged,
        "total_anomalies": anomalies,
        "coverage": coverage,
        "results": results,
    }))
}

async fn is_unchanged(c: &Contract, snapshot: &Value) -> Result<bool> {
    db::query!(
        "SELECT EXISTS (SELECT 1 FROM crawl_notice_snapshots
        WHERE source={c.source} AND contract_id={c.contract_id} AND snapshot={snapshot}::jsonb)"
    )
    .use_write_connection()
    .scalar::<bool>()
    .await?
    .or_abort(500)
}
