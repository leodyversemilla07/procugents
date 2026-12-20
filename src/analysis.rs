use crate::{
    rules::{self, Contract},
    sources,
};
use axum::{Json, extract::Query};
use laravel::{OrAbort, Result, db};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::LazyLock;
use tokio::sync::broadcast;
pub static EVENTS: LazyLock<broadcast::Sender<String>> =
    LazyLock::new(|| broadcast::channel(256).0);

pub async fn analyze(Json(c): Json<Contract>) -> Result<Json<Value>> {
    let notice = if sources::live() {
        sources::notices()
            .await
            .ok()
            .and_then(|rows| rows.into_iter().find(|r| r["notice_id"] == c.contract_id))
    } else {
        sources::fixture(&c.contract_id)
    }
    .unwrap_or_else(|| json!({"source":"unavailable"}));
    Ok(Json(run(c, notice).await?))
}

pub async fn run(c: Contract, notice: Value) -> Result<Value> {
    evaluate(c, notice, true).await
}
pub async fn evaluate(c: Contract, notice: Value, save: bool) -> Result<Value> {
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
    let (price, llm) = tokio::join!(sources::market(&c), sources::llm(&c));
    let mut result = rules::evaluate(&c, price, llm, notice);
    if !save {
        return Ok(result);
    }
    let mut record = result.clone();
    record["alert_triggered"] = json!(i32::from(result["alert_triggered"] == true));
    // A single statement commits the analysis and its alerts together. Never publish before commit.
    let row=db::query!("WITH r AS (SELECT * FROM jsonb_populate_record(NULL::procurement_analysis,{record}::jsonb)),
 saved AS (INSERT INTO procurement_analysis
 (contract_id,contract_description,contract_amount,agency,source,svp_category,status,
 legal_findings,price_findings,scraping_results,llm_analysis,anomalies,alerts_created,
 bid_findings,bid_flags,bid_risk_score,doc_findings,doc_flags,doc_risk_score,
 final_risk_score,all_flags,all_citations,alert_triggered,alert_report,created_at,updated_at)
 SELECT contract_id,contract_description,contract_amount,agency,source,svp_category,status,
 legal_findings,price_findings,scraping_results,llm_analysis,anomalies,alerts_created,
 bid_findings,bid_flags,bid_risk_score,doc_findings,doc_flags,doc_risk_score,
 final_risk_score,all_flags,all_citations,alert_triggered,alert_report,now() AT TIME ZONE 'UTC',now() AT TIME ZONE 'UTC' FROM r
 RETURNING id,contract_id,alerts_created,created_at),
 emitted AS (INSERT INTO alerts (title,description,level,severity,contract_id,status,false_positive,created_at)
 SELECT item->>'title',item->>'description','high','high',contract_id,'pending',0,created_at
 FROM saved CROSS JOIN LATERAL jsonb_array_elements(alerts_created) item)
 SELECT id FROM saved").insert_returning().await?.or_abort(500)?;
    let id: i32 = row.try_get("id")?;
    result["id"] = json!(id);
    if result["alert_triggered"] == true {
        let event = json!({"channel":"dashboard:updates","event":{"kind":"alert_triggered","contract_id":c.contract_id,"description":c.contract_description,"agency":c.agency,"final_risk_score":result["final_risk_score"]}});
        let _ = EVENTS.send(event.to_string());
    }
    Ok(result)
}

#[derive(Deserialize)]
pub struct Crawl {
    agency: Option<String>,
}
pub async fn crawl(Query(q): Query<Crawl>) -> Result<Json<Value>> {
    Ok(Json(scan(q.agency).await?))
}
pub async fn scan(agency: Option<String>) -> Result<Value> {
    let notices = sources::notices().await?;
    let mut results = vec![];
    let mut anomalies = 0;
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
            contract_id: n["notice_id"].as_str().unwrap_or_default().into(),
            contract_description: n["title"].as_str().unwrap_or_default().into(),
            contract_amount: amount,
            agency: agency.into(),
            source: n["source"].as_str().unwrap_or("mock").into(),
            procurement_type: n["procurement_method"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .replace(' ', "_"),
            ..Default::default()
        };
        let result = run(c, n).await?;
        anomalies += result["anomalies"].as_array().map_or(0, Vec::len);
        results.push(result);
    }
    Ok(
        json!({"demo":!sources::live(),"total_analyzed":results.len(),"total_anomalies":anomalies,"results":results}),
    )
}
