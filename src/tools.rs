use crate::{analysis, dashboard, protocols::skill, rules::Contract, sources};
use serde_json::{Value as V, json};
use std::sync::LazyLock;
static LEGAL: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../resources/rules.json")).unwrap());

pub fn catalog() -> V {
    let schemas = [
        (
            "analyze_procurement",
            "contract_id contract_description contract_amount agency bidders market_price procurement_type procurement_law abc_amount hope_approval_proof save_to_db",
        ),
        (
            "quick_legal_check",
            "procurement_type procurement_law abc_amount",
        ),
        ("quick_price_check", "contract_amount market_price"),
        ("get_thresholds", ""),
        ("list_flags_by_agent", "agent_name"),
        ("lookup_legal_citation", "flag_code"),
        ("search_philgeps", "keyword"),
        ("get_agency_procurement", "agency limit"),
        ("check_notice_compliance", "notice_id"),
        ("search_procurement_prices", "item_name agency year"),
        ("compare_market_price", "item_name reported_price"),
        ("doc_check", "documents"),
        ("get_alerts", "status level limit"),
        (
            "create_alert",
            "title description level related_contract_id",
        ),
        ("resolve_alert", "alert_id resolution_notes"),
        ("send_alert", "alert_id channel"),
    ];
    let tools:Vec<_>=schemas.iter().map(|(name,keys)|{
 let mut props=json!({});
 for key in keys.split_whitespace(){
 props[key]=match key{
 "contract_amount"|"market_price"|"reported_price"=>json!({"type":"number"}),
 "abc_amount"=>json!({"type":["number","string"],"description":"Approved Budget for the Contract in PHP"}),
 "procurement_law"=>json!({"type":"string","description":"Applicable legal regime; the SVP screen supports ra_12009"}),
 "year"|"limit"|"alert_id"=>json!({"type":"integer"}),
 "bidders"=>json!({"type":"array","items":{"type":"object"}}),
 "documents"=>json!({"type":"object"}),
 "hope_approval_proof"|"save_to_db"=>json!({"type":"boolean"}),
 _=>json!({"type":"string"})};
 }
 json!({"name":name,"description":name.replace('_'," "),"inputSchema":{"type":"object","properties":props}})
 }).collect();
    json!({"tools":tools})
}

fn decode<T: serde::de::DeserializeOwned>(p: V) -> Result<T, i32> {
    serde_json::from_value(p).map_err(|_| -32602)
}
pub async fn call(name: &str, p: &V) -> Result<V, i32> {
    let text = |key: &str| p[key].as_str().unwrap_or_default();
    match name {
        "analyze_procurement" => {
            let c: Contract = decode(p.clone())?;
            analysis::evaluate(c, json!({"source":"MCP"}), p["save_to_db"] == true)
                .await
                .map_err(|_| -32603)
        }
        "get_thresholds" => {
            let mut thresholds = LEGAL["thresholds"].clone();
            thresholds["svp_max"] = json!(crate::rules::NGPA_SVP_GENERAL_CEILING);
            thresholds["svp_philgeps_posting_threshold"] =
                json!(crate::rules::NGPA_SVP_POSTING_THRESHOLD);
            Ok(thresholds)
        }
        "lookup_legal_citation" => {
            let mut flag = LEGAL["agent_red_flags"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(V::as_array)
                .flatten()
                .find(|f| f["flag"] == p["flag_code"])
                .cloned()
                .ok_or(-32602)?;
            flag["description"] = LEGAL["iiueeu_classifications"]
                [flag["iiueeu"].as_str().unwrap_or_default()]["description"]
                .clone();
            Ok(flag)
        }
        "list_flags_by_agent" => {
            let agent = text("agent_name").trim_end_matches("_agent");
            let entries = &LEGAL["agent_red_flags"];
            Ok(entries
                .get(agent)
                .or_else(|| entries.get(format!("{agent}_agent")))
                .cloned()
                .unwrap_or_else(|| json!([])))
        }
        "get_agency_procurement" | "check_notice_compliance" => {
            let items = sources::notices().await.map_err(|_| -32603)?;
            if name == "check_notice_compliance" {
                return Ok(items
                    .into_iter()
                    .find(|n| n["notice_id"] == p["notice_id"])
                    .unwrap_or(V::Null));
            }
            let agency = text("agency").to_lowercase();
            let rows: Vec<_> = items
                .into_iter()
                .filter(|n| {
                    n["agency"]
                        .as_str()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&agency)
                })
                .take(p["limit"].as_u64().unwrap_or(20) as usize)
                .collect();
            Ok(json!(rows))
        }
        "search_procurement_prices" => {
            let query = format!(
                "{} {} {}",
                text("item_name"),
                text("agency"),
                p["year"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or_default()
            );
            Ok(sources::search(&query)
                .await
                .unwrap_or_else(|| json!({"query":query,"results":[]})))
        }
        "compare_market_price" => Ok(sources::market(&Contract {
            contract_description: text("item_name").into(),
            contract_amount: p["reported_price"].as_f64().ok_or(-32602)?,
            ..Default::default()
        })
        .await),
        "create_alert" => {
            let title = p["title"].as_str().ok_or(-32602)?;
            let desc = text("description");
            let id = p["related_contract_id"]
                .as_str()
                .unwrap_or_else(|| text("contract_id"));
            let level = p["level"].as_str().unwrap_or("medium");
            let row=laravel::db::query!("INSERT INTO alerts(title,description,contract_id,status,severity,level,created_at) VALUES({title},{desc},{id},'pending',{level},{level},now()) RETURNING to_jsonb(alerts)").insert_returning().await.map_err(|_|-32603)?.ok_or(-32603)?;
            row.try_get(0).map_err(|_| -32603)
        }
        "get_alerts" => {
            let mut args = p.clone();
            if !args.is_object() {
                args = json!({});
            }
            args["severity"] = p["level"].clone();
            let mut data = dashboard::alerts(decode(args)?).await.map_err(|_| -32603)?;
            data["alerts"] = data["items"].clone();
            Ok(data)
        }
        "resolve_alert" => {
            let id = decode(p["alert_id"].clone())?;
            let data = dashboard::resolve(id, decode(p.clone())?)
                .await
                .map_err(|_| -32603)?;
            Ok(json!({"resolved":true,"alert_id":id,"alert":data}))
        }
        "send_alert" => {
            if !matches!(text("channel"), "" | "console") {
                return Err(-32004);
            }
            let id: i32 = decode(p["alert_id"].clone())?;
            let title = laravel::db::query!("SELECT title FROM alerts WHERE id={id}")
                .scalar::<String>()
                .await
                .map_err(|_| -32603)?
                .ok_or(-32602)?;
            eprintln!("Alert {id}: {title}");
            Ok(json!({"sent":true,"channel":"console","alert_id":id}))
        }
        "quick_legal_check" | "quick_price_check" | "search_philgeps" | "doc_check" => {
            skill(name, p.clone()).await
        }
        _ => Err(-32601),
    }
}
