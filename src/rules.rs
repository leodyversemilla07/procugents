use laravel::numeric::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, BTreeSet};

const LEGACY_DOCUMENT_AMOUNT: f64 = 1_000_000.;
pub const NGPA_SVP_GENERAL_CEILING: i64 = 2_000_000;
pub const NGPA_SVP_POSTING_THRESHOLD: i64 = 200_000;
const NGPA_SVP_CITATION: &str = "RA 12009 IRR Sec 34.1";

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
    #[serde(flatten)]
    pub procurement: ProcurementContext,
    #[serde(default)]
    pub bidders: Vec<V>,
    #[serde(default)]
    pub hope_approval_proof: bool,
    pub market_price: Option<f64>,
}

#[derive(Default, Deserialize, Serialize)]
pub struct ProcurementContext {
    #[serde(default)]
    pub procurement_type: String,
    pub procurement_law: Option<String>,
    pub abc_amount: Option<Decimal>,
}

impl ProcurementContext {
    fn mode(&self) -> String {
        let normalized = self
            .procurement_type
            .split(|c: char| c.is_whitespace() || matches!(c, '_' | '-'))
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("_")
            .to_ascii_lowercase();
        match normalized.as_str() {
            "small_value_procurement" => "svp".into(),
            "competitive_bidding" => "public_bidding".into(),
            _ => normalized,
        }
    }

    pub fn legal(&self) -> V {
        let mode = self.mode();
        let applicable = self.procurement_law.as_deref() == Some("ra_12009");
        let budget = self
            .abc_amount
            .as_ref()
            .filter(|abc| *abc > &Decimal::from(0));
        let (status, reason) = match (mode.as_str(), applicable, budget) {
            ("svp", true, Some(abc)) => {
                let over = abc > &Decimal::from(NGPA_SVP_GENERAL_CEILING);
                let reason = if over {
                    "Approved budget exceeds the general SVP ceiling of PHP 2,000,000."
                } else {
                    "Approved budget is within the general ceiling. Lower LGU ceilings may apply."
                };
                return json!({
                    "status": if over { "above_general_ceiling" } else { "within_general_ceiling" },
                    "reason": reason, "threshold_compliant": !over, "threshold": NGPA_SVP_GENERAL_CEILING,
                    "required_process": V::Null, "abc_amount": abc,
                    "philgeps_posting_required": abc > &Decimal::from(NGPA_SVP_POSTING_THRESHOLD),
                    "violations": if over { vec![reason] } else { vec![] }, "law": NGPA_SVP_CITATION,
                });
            }
            ("svp", false, _) => (
                "not_assessed",
                "The applicable procurement law was not established as RA 12009.",
            ),
            ("svp", true, None) => (
                "not_assessed",
                "The approved budget for the contract (ABC) is missing or invalid.",
            ),
            (
                "public_bidding"
                | "shopping"
                | "negotiated"
                | "negotiated_procurement"
                | "direct_contracting",
                _,
                _,
            ) => (
                "not_applicable",
                "The reported procurement method is not Small Value Procurement.",
            ),
            _ => (
                "not_assessed",
                "The procurement method is missing or not recognized for this check.",
            ),
        };
        json!({"status": status, "reason": reason, "threshold_compliant": V::Null, "threshold": V::Null,
            "required_process": V::Null, "abc_amount": budget, "philgeps_posting_required": V::Null,
            "violations": [], "law": V::Null})
    }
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
    if matches!(mode, "shopping" | "negotiated" | "direct_contracting")
        && c.contract_amount > LEGACY_DOCUMENT_AMOUNT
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
                open && c.contract_amount > LEGACY_DOCUMENT_AMOUNT && docs["bid_security"] != true,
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
    let mode = c.procurement.mode();
    let legal = c.procurement.legal();
    let (bid, doc) = bidder_checks(c, &mode);
    let mut flags = vec![];
    for v in legal["violations"].as_array().unwrap() {
        flags.push(flag(
            "legal",
            "svp_over_threshold",
            NGPA_SVP_CITATION,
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
            contract_amount: LEGACY_DOCUMENT_AMOUNT + 1.,
            procurement: ProcurementContext {
                procurement_type: "public_bidding".into(),
                ..Default::default()
            },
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
    fn svp_uses_the_approved_budget_and_inclusive_general_ceiling() {
        let mut c = Contract {
            contract_amount: 2_500_000.,
            procurement: ProcurementContext {
                procurement_type: " Small Value Procurement ".into(),
                procurement_law: Some("ra_12009".into()),
                abc_amount: Some(Decimal::from(2_000_000)),
            },
            ..Default::default()
        };
        let output = audit(&c);
        assert_eq!(output["legal_findings"]["status"], "within_general_ceiling");
        assert_eq!(output["all_flags"], json!([]));

        c.contract_amount = 1_500_000.;
        c.procurement.abc_amount = Some("2000000.01".parse().unwrap());
        let output = audit(&c);
        assert_eq!(output["legal_findings"]["status"], "above_general_ceiling");
        assert_eq!(output["all_flags"].as_array().unwrap().len(), 1);
        assert_eq!(output["all_flags"][0]["flag"], "svp_over_threshold");
    }

    #[test]
    fn svp_posting_uses_the_approved_budget() {
        let mut procurement = ProcurementContext {
            procurement_type: "svp".into(),
            procurement_law: Some("ra_12009".into()),
            abc_amount: Some(Decimal::from(200_000)),
        };
        assert_eq!(procurement.legal()["philgeps_posting_required"], false);
        procurement.abc_amount = Some("200000.01".parse().unwrap());
        assert_eq!(procurement.legal()["philgeps_posting_required"], true);
    }

    #[test]
    fn svp_without_an_applicable_law_or_approved_budget_is_not_assessed() {
        let mut procurement = ProcurementContext {
            procurement_type: "svp".into(),
            abc_amount: Some(Decimal::from(3_000_000)),
            ..Default::default()
        };
        for law in [None, Some("ra_9184")] {
            procurement.procurement_law = law.map(str::to_owned);
            assert_eq!(procurement.legal()["status"], "not_assessed");
            assert_eq!(procurement.legal()["threshold_compliant"], V::Null);
        }
        procurement.procurement_law = Some("ra_12009".into());
        for budget in [None, Some(Decimal::from(0)), Some(Decimal::from(-1))] {
            procurement.abc_amount = budget;
            assert_eq!(procurement.legal()["status"], "not_assessed");
            assert_eq!(procurement.legal()["threshold_compliant"], V::Null);
        }
    }

    #[test]
    fn no_baseline_or_bidders_is_not_an_alert() {
        let output = audit(&Contract {
            contract_amount: LEGACY_DOCUMENT_AMOUNT,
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
            contract_amount: LEGACY_DOCUMENT_AMOUNT + 1.,
            procurement: ProcurementContext {
                procurement_type: "negotiated".into(),
                ..Default::default()
            },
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
            procurement: ProcurementContext {
                procurement_type: "svp".into(),
                ..Default::default()
            },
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
