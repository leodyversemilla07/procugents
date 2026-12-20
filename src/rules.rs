use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, BTreeSet};

pub const SVP: f64 = 1_000_000.;
#[derive(Default, Deserialize, Serialize)]
pub struct Contract {
    pub contract_id: String,
    pub contract_description: String,
    pub contract_amount: f64,
    #[serde(default)]
    pub agency: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub svp_category: String,
    #[serde(default)]
    pub procurement_type: String,
    #[serde(default)]
    pub bidders: Vec<V>,
    #[serde(default)]
    pub hope_approval_proof: bool,
    pub market_price: Option<f64>,
}

pub fn legal(amount: f64) -> V {
    let over = amount > SVP;
    let mut violations = vec![];
    if over {
        violations.extend([
            "Amount exceeds SVP threshold (PHP 1,000,000)",
            "Requires competitive bidding (amount > PHP 1,000,000)",
        ]);
    }
    json!({"threshold_compliant":!over,"threshold":SVP,"required_process":if over{"competitive bidding"}else{"small value procurement"},
 "philgeps_posting_required":amount>50000.,"violations":violations,"law":"RA 12009 (2024)"})
}
pub fn price(amount: f64, baseline: Option<f64>, source: &str) -> V {
    let baseline = baseline.filter(|x| *x > 0.);
    let threshold = baseline.map(|x| x * 1.3);
    let (flag, reason) = match threshold {
        None => ("unknown", "No market baseline available for comparison"),
        Some(x) if amount > x => (
            "potential_inflation",
            "Price exceeds market baseline by more than 30%",
        ),
        _ => ("normal", "Price within market baseline allowance"),
    };
    json!({"amount":amount,"flag":flag,"reason":reason,"baseline":baseline,"market_price":baseline,"inflation_threshold":threshold,"source":source,
 "pct_above_market":baseline.map(|x|((amount/x-1.)*1000.).round()/10.)})
}
fn flag(
    agent: &str,
    code: &str,
    citation: &str,
    class: &str,
    severity: i32,
    description: &str,
) -> V {
    let law = citation
        .split(" Sec")
        .next()
        .unwrap()
        .split(" Annex")
        .next()
        .unwrap();
    json!({"type":agent,"source_agent":agent,"flag":code,"citation":citation,"law_source":law,
 "iiueeu":class,"severity":severity,"description":description})
}
fn risk(flags: &[V]) -> i64 {
    flags
        .iter()
        .filter_map(|f| f["severity"].as_i64())
        .max()
        .unwrap_or(1)
}
fn bidder_checks(c: &Contract, mode: &str) -> (Vec<V>, Vec<V>) {
    let mut bid = vec![];
    let mut doc = vec![];
    let open = mode == "public_bidding";
    let count = c.bidders.len();
    let synthetic = count > 0 && c.bidders.iter().all(|b| b["synthetic"] == true);
    if open && (1..3).contains(&count) {
        let mut f = flag(
            "bid",
            "less_than_3_bidders",
            "RA 9184 IRR Sec 52.1",
            "IR",
            4,
            &format!("Only {count} bidder(s) in open bidding."),
        );
        f["bidder_count"] = json!(count);
        bid.push(f);
    }
    if matches!(
        mode,
        "svp" | "shopping" | "negotiated" | "direct_contracting"
    ) && c.contract_amount > SVP
        && !c.hope_approval_proof
    {
        let f = flag(
            "bid",
            "alt_mode_no_hope_approval",
            "RA 12009 IRR Rule XVI Sec 2",
            "I",
            5,
            "No HoPE written approval on file for alternative procurement above the threshold.",
        );
        bid.push(f.clone());
        let mut d = f;
        d["source_agent"] = json!("doc");
        d["type"] = json!("doc");
        d["missing_doc"] = json!("HoPE written approval");
        doc.push(d);
    }
    let mut groups = BTreeMap::new();
    for b in &c.bidders {
        let name = b["name"].as_str().unwrap_or("Unknown bidder");
        let address = b["address"].as_str().unwrap_or("").trim().to_lowercase();
        let mut directors: Vec<_> = b["directors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        directors.sort();
        for (reason, key) in [
            ("shared_address", address),
            ("shared_directors", directors.join(", ")),
        ] {
            if !key.is_empty() {
                groups
                    .entry((reason, key))
                    .or_insert_with(Vec::new)
                    .push(name);
            }
        }
        if b["nfcc"]
            .as_f64()
            .is_some_and(|x| x > 0. && x < c.contract_amount)
        {
            let mut f = flag(
                "bid",
                "insufficient_nfcc",
                "RA 12009 IRR Sec 42.3",
                "IR",
                4,
                &format!("{name} has NFCC below the contract amount."),
            );
            f["nfcc"] = b["nfcc"].clone();
            f["bidder_name"] = json!(name);
            bid.push(f);
        }
        let docs = &b["documents"];
        for (missing, code, item, citation, score) in [
            (
                docs["philgeps_reg"] == false,
                "missing_philgeps_registration",
                "PhilGEPS Certificate of Registration",
                "COA 2023-004 Annex A Item 1",
                3,
            ),
            (
                docs["business_permit"] == false,
                "missing_business_permit",
                "Business Permit",
                "COA 2023-004 Annex A Item 2",
                3,
            ),
            (
                open && c.contract_amount > SVP && docs["bid_security"] != true,
                "missing_bid_security",
                "Bid Security",
                "RA 12009 IRR Sec 45.1",
                4,
            ),
            (
                (open || mode == "shopping") && b["pcab_license"] != true,
                "missing_pcab_license",
                "PCAB contractor license",
                "RA 12009 IRR Annex H Appendix A Sec 3",
                4,
            ),
        ] {
            if missing {
                let mut f = flag(
                    "doc",
                    code,
                    citation,
                    "IR",
                    score,
                    &format!("{name} lacks {item}."),
                );
                f["missing_doc"] = json!(item);
                f["bidder_name"] = json!(name);
                f["synthetic"] = json!(b["synthetic"] == true);
                doc.push(f);
            }
        }
    }
    for ((reason, key), names) in groups
        .into_iter()
        .filter(|(_, names)| names.len() > 1)
        .take(3)
    {
        let mut f = flag(
            "bid",
            "dummy_bidders",
            "COA 2023-004 Sec 5.1",
            "I",
            5,
            &format!(
                "{} share {} ({key}).",
                names.join(", "),
                reason.replace('_', " ")
            ),
        );
        f["reason"] = json!(reason);
        f["names"] = json!(names);
        bid.push(f);
    }
    for f in &mut bid {
        f["synthetic"] = json!(synthetic);
    }
    (bid, doc)
}

pub fn evaluate(c: &Contract, prices: V, llm: V, notice: V) -> V {
    let mode = if c.procurement_type.is_empty() {
        "public_bidding"
    } else {
        &c.procurement_type
    };
    let legal = legal(c.contract_amount);
    let (bid, doc) = bidder_checks(c, mode);
    let mut flags = vec![];
    for v in legal["violations"].as_array().unwrap() {
        flags.push(flag(
            "legal",
            "svp_over_threshold",
            "RA 12009 Sec 26",
            "I",
            5,
            v.as_str().unwrap(),
        ));
    }
    if prices["flag"] == "potential_inflation" {
        flags.push(flag(
            "price",
            "price_30pct_above_market",
            "COA 2023-004 Sec 4.2",
            "E",
            4,
            prices["reason"].as_str().unwrap_or("Price above market"),
        ));
    }
    flags.extend(bid.iter().chain(&doc).cloned());
    let score = risk(&flags);
    for text in llm["anomalies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(V::as_str)
    {
        flags.push(flag("llm", "llm_textual_anomaly", "n/a", "U", 3, text));
    }
    let citations: BTreeSet<_> = flags
        .iter()
        .filter_map(|f| f["citation"].as_str())
        .filter(|s| *s != "n/a")
        .collect();
    let alerts: Vec<_> = flags
        .iter()
        .filter(|f| f["severity"].as_i64().unwrap_or(0) >= 4)
        .map(|f| json!({"title":f["flag"],"severity":f["severity"],"description":f["description"]}))
        .collect();
    let triggered = !alerts.is_empty();
    let report = triggered.then(|| {
        let mut text = format!(
            "COA review draft — {}\n{} • PHP {:.2}\nRisk {score}/5\n",
            c.contract_id, c.contract_description, c.contract_amount
        );
        for f in &flags {
            text.push_str(&format!(
                "\n[{}] {} ({})",
                f["iiueeu"].as_str().unwrap(),
                f["description"].as_str().unwrap(),
                f["citation"].as_str().unwrap()
            ));
        }
        text.push_str("\nVerify original records and obtain an explanation before taking action.");
        text
    });
    let findings = json!({"procurement_type":mode,"bidders_checked":c.bidders.len(),"bidder_count":c.bidders.len(),"hope_approval_proof":c.hope_approval_proof,"status":"completed"});
    json!({"contract_id":c.contract_id,"contract_description":c.contract_description,"contract_amount":c.contract_amount,"agency":c.agency,"source":c.source,"svp_category":c.svp_category,
 "legal_findings":legal,"price_findings":prices,"scraping_results":notice,"llm_analysis":llm,
 "bid_flags":bid,"bid_risk_score":risk(&bid),"bid_findings":findings,
 "doc_flags":doc,"doc_risk_score":risk(&doc),"doc_findings":findings,
 "status":"completed","all_flags":flags,"all_citations":citations,"anomalies":flags,"alerts_created":alerts,"alerts":alerts,"alert_triggered":triggered,"alert_report":report,"final_risk_score":score})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        assert_eq!(legal(SVP)["threshold_compliant"], true);
        assert_eq!(legal(50000.)["philgeps_posting_required"], false);
        assert_eq!(price(130., Some(100.), "test")["flag"], "normal");
        assert_eq!(
            price(131., Some(100.), "test")["flag"],
            "potential_inflation"
        );
        assert_eq!(price(131., None, "test")["flag"], "unknown");
    }
    #[test]
    fn bidders() {
        let c = Contract {
            contract_amount: SVP + 1.,
            bidders: vec![
                json!({"address":"ABC","nfcc":1,"documents":{"business_permit":false}}),
                json!({"address":" abc "}),
            ],
            ..Default::default()
        };
        let result = evaluate(&c, V::Null, V::Null, V::Null);
        for code in [
            "dummy_bidders",
            "less_than_3_bidders",
            "missing_business_permit",
            "missing_bid_security",
            "insufficient_nfcc",
            "svp_over_threshold",
        ] {
            assert!(
                result["all_flags"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f["flag"] == code)
            );
        }
        assert_eq!(result["final_risk_score"], 5);
    }
}

#[cfg(test)]
mod regression {
    use super::*;
    fn audit(c: &Contract) -> V {
        evaluate(
            c,
            price(c.contract_amount, c.market_price, "test"),
            json!({"available":false}),
            V::Null,
        )
    }
    #[test]
    fn no_baseline_or_bidders_is_not_an_alert() {
        let output = audit(&Contract {
            contract_amount: SVP,
            ..Default::default()
        });
        assert_eq!(output["price_findings"]["flag"], "unknown");
        assert_eq!(output["alert_triggered"], false);
        assert_eq!(output["final_risk_score"], 1);
        assert_eq!(output["all_flags"], json!([]));
    }
    #[test]
    fn alternative_procurement_approval_is_respected() {
        let mut c = Contract {
            contract_amount: SVP + 1.,
            procurement_type: "negotiated".into(),
            ..Default::default()
        };
        assert_eq!(
            audit(&c)["doc_flags"][0]["flag"],
            "alt_mode_no_hope_approval"
        );
        c.hope_approval_proof = true;
        assert_eq!(audit(&c)["doc_flags"], json!([]));
    }
    #[test]
    fn matching_directors_ignore_case_and_order() {
        let c = Contract {
            bidders: vec![
                json!({"directors":["A","B"],"synthetic":true}),
                json!({"directors":["b","a"],"synthetic":true}),
            ],
            ..Default::default()
        };
        let output = audit(&c);
        let flag = output["bid_flags"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["reason"] == "shared_directors")
            .unwrap();
        assert_eq!(flag["synthetic"], true);
        assert_eq!(flag["severity"], 5);
    }
    #[test]
    fn document_gaps_are_distinguished_from_unknowns() {
        let c = Contract {
            procurement_type: "svp".into(),
            bidders: vec![json!({"documents":{"philgeps_reg":false}})],
            ..Default::default()
        };
        let output = audit(&c);
        assert_eq!(output["doc_flags"].as_array().unwrap().len(), 1);
        assert_eq!(
            output["doc_flags"][0]["flag"],
            "missing_philgeps_registration"
        );
        assert_eq!(output["alert_triggered"], false);
    }
}
