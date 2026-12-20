use axum::{
    Json,
    extract::{Path, Query},
};
use laravel::{Result, db, prelude::OrAbort};
use serde::Deserialize;
use serde_json::{Value, json};
type Data = Result<Json<Value>>;

#[derive(Deserialize)]
pub struct Filter {
    limit: Option<i64>,
    offset: Option<i64>,
    min_risk: Option<i32>,
    max_risk: Option<i32>,
    alerted_only: Option<bool>,
    agency: Option<String>,
    q: Option<String>,
    min_date: Option<String>,
    max_date: Option<String>,
    status: Option<String>,
    contract_id: Option<String>,
    severity: Option<String>,
}
impl Filter {
    fn limit(&self, default: i64) -> i64 {
        self.limit.unwrap_or(default).clamp(1, 500)
    }
}

pub async fn stats() -> Data {
    let row=db::query!("SELECT count(*) AS total, count(*) FILTER (WHERE alert_triggered=1 OR lower(status::text)='alerting') AS anomalies,
 (SELECT count(*) FROM alerts WHERE status!='resolved') AS active FROM procurement_analysis").select_one().await?.or_abort(500)?;
    let total: i64 = row.try_get("total")?;
    let anomalies: i64 = row.try_get("anomalies")?;
    let active: i64 = row.try_get("active")?;
    let rate = if total == 0 {
        0.
    } else {
        ((total - anomalies) as f64 * 1000. / total as f64).round() / 10.
    };
    Ok(Json(
        json!({"total_analyzed":total,"anomalies_found":anomalies,"active_alerts":active,"compliance_rate":rate}),
    ))
}

pub async fn analyses(Query(f): Query<Filter>) -> Data {
    let limit = f.limit(50);
    let min = f.min_risk.unwrap_or(0);
    let max = f.max_risk.unwrap_or(5);
    let only = f.alerted_only.unwrap_or(false);
    let agency = format!("%{}%", f.agency.unwrap_or_default());
    let search = format!("%{}%", f.q.unwrap_or_default());
    let rows=db::query!("SELECT to_jsonb(a) FROM (
 SELECT id,contract_id,contract_description,contract_amount,coalesce(agency,'') agency,coalesce(source,'') source,
 lower(status::text) status,CASE WHEN jsonb_typeof(anomalies)='array' THEN jsonb_array_length(anomalies) ELSE 0 END anomalies_count,
 coalesce(final_risk_score,1) final_risk_score,coalesce(alert_triggered=1,false) alert_triggered,created_at
 FROM procurement_analysis WHERE coalesce(final_risk_score,1) BETWEEN {min} AND {max}
 AND (NOT {only} OR alert_triggered=1) AND coalesce(agency,'') ILIKE {agency}
 AND (contract_id ILIKE {search} OR contract_description ILIKE {search})
 ORDER BY created_at DESC,id DESC LIMIT {limit}) a").select().await?;
    let mut values = vec![];
    for row in rows {
        values.push(row.try_get::<Value>(0)?);
    }
    Ok(Json(Value::Array(values)))
}

pub async fn detail(Path(id): Path<i32>) -> Data {
    let mut data =
        db::query!("SELECT to_jsonb(p) - 'error' FROM procurement_analysis p WHERE id={id}")
            .scalar::<Value>()
            .await?
            .or_abort(404)?;
    data["alerts"] = data["alerts_created"].clone();
    data["alert_triggered"] = json!(data["alert_triggered"] == 1);
    for field in [
        "alerts",
        "all_flags",
        "all_citations",
        "bid_flags",
        "doc_flags",
        "anomalies",
    ] {
        if data[field].is_null() {
            data[field] = json!([]);
        }
    }
    for field in ["agency", "source"] {
        if data[field].is_null() {
            data[field] = json!("");
        }
    }
    Ok(Json(data))
}

pub async fn alerts(Query(f): Query<Filter>) -> Data {
    let limit = f.limit(50);
    let offset = f.offset.unwrap_or(0).max(0);
    let status = f.status.unwrap_or_default();
    let contract = f.contract_id.unwrap_or_default();
    let severity = f.severity.unwrap_or_default();
    let data=db::query!("WITH filtered AS (SELECT * FROM alerts WHERE
 ({status}::text='' OR status={status}) AND ({contract}::text='' OR contract_id={contract})
 AND ({severity}::text='' OR severity={severity})),
 page AS (SELECT * FROM filtered ORDER BY created_at DESC,id DESC LIMIT {limit} OFFSET {offset})
 SELECT jsonb_build_object('total',(SELECT count(*) FROM filtered),'limit',{limit}::bigint,'offset',{offset}::bigint,
 'items',coalesce(jsonb_agg(to_jsonb(page)||jsonb_build_object('false_positive',coalesce(false_positive=1,false))),'[]')) FROM page").scalar::<Value>().await?.or_abort(500)?;
    Ok(Json(data))
}
#[derive(Deserialize)]
pub struct Resolution {
    resolution_notes: Option<String>,
    false_positive: Option<bool>,
    fp_category: Option<String>,
}
pub async fn resolve(Path(id): Path<i32>, Json(body): Json<Resolution>) -> Data {
    let notes = body.resolution_notes.unwrap_or_default();
    let fp = body.false_positive.unwrap_or(false);
    let category = body.fp_category;
    let row=db::query!("UPDATE alerts SET status='resolved',resolved_at=now() AT TIME ZONE 'UTC',
 resolution_notes=coalesce(nullif({notes}::text,''),resolution_notes),false_positive=CASE WHEN {fp} THEN 1 ELSE false_positive END,
 fp_category=coalesce({category}::text,fp_category) WHERE id={id}
 RETURNING to_jsonb(alerts)||jsonb_build_object('false_positive',coalesce(false_positive=1,false))").update_returning().await?.or_abort(404)?;
    Ok(Json(row.try_get(0)?))
}

pub async fn cohorts(Query(f): Query<Filter>) -> Data {
    let limit = f.limit(20);
    let min = f.min_risk.unwrap_or(0);
    let start = f.min_date;
    let end = f.max_date;
    let rows=db::query!("SELECT to_jsonb(c) FROM (
 SELECT agency,count(*) contract_count,sum(contract_amount) total_amount,
 'PHP '||to_char(sum(contract_amount),'FM999,999,999,999,999,990.00') total_amount_formatted,
 round(avg(coalesce(final_risk_score,1)),1) avg_risk_score,max(coalesce(final_risk_score,1)) max_risk_score,
 count(*) FILTER(WHERE alert_triggered=1) alert_count,count(*) FILTER(WHERE final_risk_score>=4) high_risk_count,
 count(*) FILTER(WHERE jsonb_typeof(anomalies)='array' AND anomalies!='[]'::jsonb) anomaly_count,
 round(100.0*count(*) FILTER(WHERE jsonb_typeof(anomalies)='array' AND anomalies!='[]'::jsonb)/count(*),1) anomaly_rate,
 round(100.0*count(*) FILTER(WHERE alert_triggered IS DISTINCT FROM 1)/count(*),1) compliance_rate
 FROM procurement_analysis WHERE agency!='' AND coalesce(final_risk_score,1)>={min}
 AND created_at>=coalesce({start}::text::timestamp,'-infinity')
 AND created_at<=coalesce({end}::text::timestamp,'infinity')
 GROUP BY agency ORDER BY contract_count DESC,agency LIMIT {limit}) c").select().await?;
    let mut data = vec![];
    for row in rows {
        data.push(row.try_get::<Value>(0)?);
    }
    Ok(Json(json!({"cohorts":data,"total_agencies":data.len()})))
}
