use crate::{analysis, rules, sources};
use axum::{
    Json,
    extract::Path,
    response::{IntoResponse, Response},
};
use laravel::Application;
use serde_json::{Value as V, json};
use std::{
    collections::VecDeque,
    env,
    sync::{LazyLock, Mutex},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

static TASKS: LazyLock<Mutex<VecDeque<V>>> = LazyLock::new(Default::default);
fn base() -> String {
    env::var("APP_URL")
        .unwrap_or_else(|_| "http://localhost:8000".into())
        .trim_end_matches('/')
        .into()
}
fn card() -> V {
    let mut v: V = serde_json::from_str(include_str!("../resources/card.json")).unwrap();
    v["supported_interfaces"][0]["url"] = json!(format!("{}/a2a/jsonrpc", base()));
    v["supported_interfaces"][1]["url"] = json!(format!("{}/a2a", base()));
    v
}

pub(crate) async fn skill(name: &str, mut p: V) -> Result<V, i32> {
    let amount = p["contract_amount"].as_f64().unwrap_or(0.);
    match name {
        "legal_check" | "quick_legal_check" | "legal_compliance_check" => {
            let l = rules::legal(amount);
            Ok(
                json!({"compliant":l["threshold_compliant"],"required":l["required_process"],"threshold":rules::SVP}),
            )
        }
        "price_check" | "quick_price_check" | "price_anomaly_analysis" => {
            Ok(rules::price(amount, p["market_price"].as_f64(), "provided"))
        }
        "search" | "search_philgeps" => {
            let q = p["keyword"].as_str().unwrap_or_default().to_lowercase();
            let items: Vec<_> = sources::notices()
                .await
                .map_err(|_| -32603)?
                .into_iter()
                .filter(|n| n.to_string().to_lowercase().contains(&q))
                .collect();
            Ok(json!({"results":items}))
        }
        "doc_check" | "document_compliance_audit" => {
            let mut missing = vec![];
            for (key, label) in [
                ("business_permit", "Business Permit"),
                ("philgeps_reg", "PhilGEPS Certificate of Registration"),
            ] {
                if p["documents"][key] == false {
                    missing.push(label);
                }
            }
            Ok(json!({"compliant":missing.is_empty(),"missing_documents":missing}))
        }
        "audit" | "analyze_procurement" | "full_procurement_audit" | "bidding_integrity_scan" => {
            if !p.is_object() {
                p = json!({});
            }
            if p["contract_id"].is_null() {
                p["contract_id"] = json!(format!("PO-{}", Uuid::new_v4()));
            }
            if p["contract_description"].is_null() {
                p["contract_description"] =
                    json!(p["description"].as_str().unwrap_or("Agent procurement"));
            }
            p["contract_amount"] = json!(amount);
            let c = serde_json::from_value(p).map_err(|_| -32602)?;
            analysis::run(c, json!({"source":"agent"}))
                .await
                .map_err(|_| -32603)
        }
        _ => Err(-32601),
    }
}

async fn send(message: &V) -> Result<V, i32> {
    if !message.is_object() {
        return Err(-32602);
    }
    let parts = message["parts"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or(-32005)?;
    let data = parts.iter().find_map(|p| p.get("data")).unwrap_or(&V::Null);
    let text = parts[0]["text"].as_str().unwrap_or_default().to_lowercase();
    let name = data["skill"].as_str().unwrap_or_else(|| {
        if text.contains("legal") {
            "legal_check"
        } else if text.contains("price") {
            "price_check"
        } else {
            "audit"
        }
    });
    let id = format!("task-{}", Uuid::new_v4());
    let ctx = message["context_id"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("ctx-{}", Uuid::new_v4()));
    let output = skill(name, data["params"].clone()).await;
    let state = if output.is_ok() {
        "completed"
    } else {
        "failed"
    };
    let result = output.unwrap_or_else(|code| json!({"error":code}));
    let reply = json!({"role":"agent","context_id":ctx,"task_id":id,"message_id":Uuid::new_v4().to_string(),"parts":[{"data":{"skill":name,"result":result}}]});
    let task = json!({"id":id,"context_id":ctx,"history":[message,reply],"artifacts":[{"artifact_id":Uuid::new_v4().to_string(),"name":format!("{name}_result"),"parts":[{"data":result}]}],
 "status":{"state":state,"message":reply,"timestamp":OffsetDateTime::now_utc().format(&Rfc3339).unwrap()}});
    let mut store = TASKS.lock().unwrap();
    store.push_front(task.clone());
    store.truncate(500);
    Ok(task)
}
fn task(id: &str) -> Result<V, i32> {
    TASKS
        .lock()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .cloned()
        .ok_or(-32001)
}
async fn dispatch(method: &str, p: &V) -> Result<V, i32> {
    match method {
        "message/send" => send(&p["message"]).await,
        "message/stream" => Err(-32004),
        "agent/authenticatedExtendedCard" => {
            let mut c = card();
            c["documentation_url"] = json!(format!("{}/docs", base()));
            Ok(c)
        }
        "tasks/get" | "tasks/subscribe" | "tasks/cancel" => {
            let id = p["id"].as_str().ok_or(-32602)?;
            let mut t = task(id)?;
            if method == "tasks/cancel" {
                return Err(-32002);
            }
            if method == "tasks/subscribe" {
                return Ok(
                    json!({"task":t,"stream_url":format!("{}/a2a/tasks/{id}:subscribe",base())}),
                );
            }
            if let Some(n) = p["history_length"].as_u64() {
                if n == 0 {
                    t.as_object_mut().unwrap().remove("history");
                } else if n == 1 {
                    t["history"] = json!([t["history"][1]]);
                }
            }
            Ok(t)
        }
        "tasks/list" => {
            let n = p["page_size"].as_u64().unwrap_or(50) as usize;
            if !(1..=100).contains(&n) {
                return Err(-32602);
            }
            let start = p["page_token"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("0")
                .parse::<usize>()
                .map_err(|_| -32602)?;
            let tasks = TASKS.lock().unwrap();
            let rows: Vec<_> = tasks
                .iter()
                .filter(|t| {
                    (p["context_id"].is_null() || t["context_id"] == p["context_id"])
                        && (p["status"].is_null() || t["status"]["state"] == p["status"])
                })
                .collect();
            let end = start.saturating_add(n).min(rows.len());
            Ok(
                json!({"tasks":rows.get(start..end).unwrap_or_default(),"page_size":n,"next_page_token":if end<rows.len(){end.to_string()}else{String::new()},"total_size":rows.len()}),
            )
        }
        m if m.starts_with("tasks/pushNotificationConfig/") => Err(-32003),
        _ => Err(-32601),
    }
}
async fn mcp(method: &str, p: &V) -> Result<V, i32> {
    match method {
        "initialize" => Ok(
            json!({"protocolVersion":"2025-03-26","capabilities":{"tools":{}},"serverInfo":{"name":"procugents","version":"1.0.0"}}),
        ),
        "ping" | "notifications/initialized" => Ok(json!({})),
        "tools/list" => Ok(crate::tools::catalog()),
        "tools/call" => {
            let res =
                crate::tools::call(p["name"].as_str().ok_or(-32602)?, &p["arguments"]).await?;
            Ok(json!({"content":[{"type":"text","text":res.to_string()}]}))
        }
        _ => Err(-32601),
    }
}
async fn rpc(body: V, is_mcp: bool) -> Response {
    let id = &body["id"];
    let method = body["method"].as_str().unwrap_or_default();
    let params = &body["params"];
    let result = if body["jsonrpc"] != "2.0" || method.is_empty() {
        Err(-32600)
    } else if !params.is_null() && !params.is_object() {
        Err(-32602)
    } else if is_mcp {
        mcp(method, params).await
    } else {
        dispatch(method, params).await
    };
    if body.get("id").is_none() && body["jsonrpc"] == "2.0" && !method.is_empty() {
        return axum::http::StatusCode::ACCEPTED.into_response();
    }
    Json(match result{Ok(r)=>json!({"jsonrpc":"2.0","id":id,"result":r}),Err(code)=>json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":match code{-32001=>"Task not found",-32002=>"Task not cancelable",-32601=>"Method not found",-32602=>"Invalid params",_=>"Request failed"}}})}).into_response()
}
async fn get(Path(key): Path<String>) -> laravel::Result<Response> {
    let task = task(key.trim_end_matches(":subscribe")).map_err(|_| laravel::abort(404))?;
    if key.ends_with(":subscribe") {
        return Ok((
            [("content-type", "text/event-stream")],
            format!("event: status-update\ndata: {task}\n\n"),
        )
            .into_response());
    }
    Ok(Json(task).into_response())
}
pub fn routes(r: &mut laravel::prelude::Router) {
    r.get("/a2a/card", async || Json(card()));
    r.post("/a2a/jsonrpc", async |Json(v): Json<V>| rpc(v, false).await);
    r.post("/mcp", async |Json(v): Json<V>| rpc(v, true).await);
    r.get("/a2a/tasks/{key}", get);
    r.post("/a2a/tasks/{key}", async |Path(key): Path<String>| {
        if let Some(id) = key.strip_suffix(":cancel")
            && task(id).is_ok()
        {
            laravel::abort(409)
        } else {
            laravel::abort(404)
        }
    });
    r.get("/docs", async || include_str!("../README.md"));
}

/// Serve MCP JSON-RPC over standard input and output.
#[laravel::console::command("mcp:stdio", long_running)]
pub async fn stdio(app: &Application) -> laravel::Result<()> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(body) = serde_json::from_str(&line) else {
            println!(
                "{}",
                json!({"jsonrpc":"2.0","error":{"code":-32700,"message":"Parse error"},"id":null})
            );
            continue;
        };
        let response = app.scope(async || rpc(body, true).await).await;
        if let Ok(bytes) = axum::body::to_bytes(response.into_body(), usize::MAX).await
            && !bytes.is_empty()
        {
            println!("{}", String::from_utf8_lossy(&bytes));
        }
    }
    Ok(())
}
