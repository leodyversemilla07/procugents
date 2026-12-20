use futures_util::{StreamExt, stream};
use regex::Regex;
use reqwest::Url;
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::LazyLock;

use super::CLIENT;

const ORIGIN: &str = "https://notices.philgeps.gov.ph";
const OPEN_LIST: &str = "/GEPS/Tender/SplashOpportunitiesSearchUI.aspx?ClickFrom=OpenOpp&DirectFrom=OpenOpp&SearchDirectFrom=SearchOpenOpp&menuIndex=3";
const AWARD_LIST: &str = "/GEPS/Tender/RecentAwardNoticeUI.aspx?menuIndex=3";
const BID_ABSTRACT: &str = "/GEPS/Tender/SplashBidNoticeAbstractUI.aspx";
const AWARD_ABSTRACT: &str = "/GEPS/R4/R3_AwardNotice_AwardAbstract.html";
const MAX_OPEN_ABSTRACTS: usize = 20;
const CONCURRENT_ABSTRACTS: usize = 4;

static HEADER: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("#dgSearchResult > tbody > tr.GridHeader").unwrap());
static ROWS: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("#dgSearchResult > tbody > tr:is(.GridItem, .GridAltItem)").unwrap()
});
static LINKS: LazyLock<Selector> = LazyLock::new(|| Selector::parse("a[href]").unwrap());
static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]{1,2})?$").unwrap()
});

#[derive(Serialize)]
pub(crate) struct Coverage {
    open_opportunities: Option<FeedCoverage>,
    recent_awards: Option<FeedCoverage>,
}

#[derive(Serialize)]
struct FeedCoverage {
    rows_listed: usize,
    notices_loaded: usize,
    rows_unreadable: usize,
    details_not_requested: usize,
}

struct Feed {
    rows_listed: usize,
    details_not_requested: usize,
    notices: Vec<Value>,
}

impl Feed {
    fn coverage(&self) -> FeedCoverage {
        FeedCoverage {
            rows_listed: self.rows_listed,
            notices_loaded: self.notices.len(),
            rows_unreadable: self.rows_listed - self.notices.len() - self.details_not_requested,
            details_not_requested: self.details_not_requested,
        }
    }
}

pub(super) async fn notices(cookie: Option<&str>) -> (Vec<Value>, Coverage) {
    let (open, awards) = tokio::join!(open_notices(cookie), awards(cookie));
    let coverage = Coverage {
        open_opportunities: open.as_ref().map(Feed::coverage),
        recent_awards: awards.as_ref().map(Feed::coverage),
    };
    let notices = open
        .into_iter()
        .chain(awards)
        .flat_map(|feed| feed.notices)
        .collect();
    (notices, coverage)
}

pub(super) async fn notice(id: &str, cookie: Option<&str>) -> Option<Value> {
    if is_id(id) {
        let mut url = page(BID_ABSTRACT);
        url.query_pairs_mut()
            .append_pair("menuIndex", "3")
            .append_pair("refID", id);
        if let Some(notice) = opportunity(url, cookie).await {
            return Some(notice);
        }
    }
    awards(cookie)
        .await?
        .notices
        .into_iter()
        .find(|n| n["contract_id"] == id || n["notice_id"] == id)
}

async fn open_notices(cookie: Option<&str>) -> Option<Feed> {
    let list = page(OPEN_LIST);
    let html = fetch(&list, cookie).await?;
    read_opportunities(&html, &list, |url| opportunity(url, cookie)).await
}

async fn read_opportunities<F: Future<Output = Option<Value>>>(
    html: &str,
    list: &Url,
    load_detail: impl FnMut(Url) -> F,
) -> Option<Feed> {
    let (rows_listed, links) = open_links(html, list)?;
    let details_not_requested = links.len().saturating_sub(MAX_OPEN_ABSTRACTS);
    let notices = stream::iter(links.into_iter().take(MAX_OPEN_ABSTRACTS))
        .map(load_detail)
        .buffered(CONCURRENT_ABSTRACTS)
        .filter_map(std::future::ready)
        .collect()
        .await;
    Some(Feed {
        rows_listed,
        details_not_requested,
        notices,
    })
}

async fn opportunity(url: Url, cookie: Option<&str>) -> Option<Value> {
    let reference = identifier(&url, "refID")?;
    let html = fetch(&url, cookie).await?;
    parse_opportunity(&html, &url, &reference)
}

async fn awards(cookie: Option<&str>) -> Option<Feed> {
    let list = page(AWARD_LIST);
    let html = fetch(&list, cookie).await?;
    parse_awards(&html, &list)
}

async fn fetch(url: &Url, cookie: Option<&str>) -> Option<String> {
    let mut request = CLIENT.get(url.clone());
    if let Some(cookie) = cookie {
        request = request.header(reqwest::header::COOKIE, cookie);
    }
    let response = request.send().await.ok()?.error_for_status().ok()?;
    if response.url().origin() != url.origin()
        || !response.url().path().eq_ignore_ascii_case(url.path())
    {
        return None;
    }
    response.text().await.ok()
}

fn open_links(html: &str, list: &Url) -> Option<(usize, Vec<Url>)> {
    let document = Html::parse_document(html);
    let header = document.select(&HEADER).next()?;
    column(header, "Closing")?;
    let title = column(header, "Title")?;
    let mut rows_listed = 0;
    let links = document
        .select(&ROWS)
        .filter_map(|row| {
            rows_listed += 1;
            let anchor = cells(row).nth(title)?.select(&LINKS).next()?;
            let url = abstract_url(list, anchor, BID_ABSTRACT)?;
            identifier(&url, "refID")?;
            Some(url)
        })
        .collect();
    Some((rows_listed, links))
}

fn parse_opportunity(html: &str, url: &Url, reference: &str) -> Option<Value> {
    let document = Html::parse_document(html);
    if field(&document, "#lblDisplayReferenceNo")? != reference
        || field(&document, "#Label34")? != "PHP"
    {
        return None;
    }
    let title = field(&document, "#lblDisplayTitle")?;
    let agency = field(&document, "#lblDisplayProcuringEntity")?;
    let budget = amount(&field(&document, "#lblDisplayBudget")?)?;
    let mut notice = json!({"notice_id": reference, "title": title, "agency": agency, "abc_amount": budget,
        "source": "philgeps", "source_url": url.as_str()});
    if let Some(method) = field(&document, "#lblDisplayProcureMode") {
        notice["procurement_method"] = json!(method);
    }
    Some(notice)
}

fn parse_awards(html: &str, list: &Url) -> Option<Feed> {
    let document = Html::parse_document(html);
    let header = document.select(&HEADER).next()?;
    let title = column(header, "Title")?;
    let value = column(header, "Amount (PHP)")?;
    let mut rows_listed = 0;
    let notices = document
        .select(&ROWS)
        .filter_map(|row| {
            rows_listed += 1;
            let anchor = cells(row).nth(title)?.select(&LINKS).next()?;
            let url = abstract_url(list, anchor, AWARD_ABSTRACT)?;
            let reference = identifier(&url, "refID")?;
            let award = identifier(&url, "awardID")?;
            let line_item = identifier(&url, "lineItemID")?;
            let title = text(anchor);
            if title.is_empty() {
                return None;
            }
            let value = amount(&text(cells(row).nth(value)?))?;
            Some(
                json!({"notice_id": reference, "award_id": award, "line_item_id": line_item,
                "contract_id": format!("{reference}-award-{award}-{line_item}"), "title": title,
                "contract_amount": value, "source": "philgeps", "source_url": url.as_str()}),
            )
        })
        .collect();
    Some(Feed {
        rows_listed,
        details_not_requested: 0,
        notices,
    })
}

fn page(path: &str) -> Url {
    Url::parse(&format!("{ORIGIN}{path}")).unwrap()
}

fn abstract_url(list: &Url, anchor: ElementRef<'_>, expected_path: &str) -> Option<Url> {
    let url = list.join(anchor.attr("href")?).ok()?;
    (url.origin() == list.origin() && url.path().eq_ignore_ascii_case(expected_path)).then_some(url)
}

fn identifier(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, value)| is_id(&value).then(|| value.into_owned()))
}

fn is_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 20 && value.bytes().all(|b| b.is_ascii_digit())
}

fn cells(row: ElementRef<'_>) -> impl Iterator<Item = ElementRef<'_>> {
    row.child_elements()
        .filter(|cell| matches!(cell.value().name(), "td" | "th"))
}

fn column(row: ElementRef<'_>, heading: &str) -> Option<usize> {
    cells(row).position(|cell| text(cell).eq_ignore_ascii_case(heading))
}

fn field(document: &Html, selector: &str) -> Option<String> {
    let value = text(document.select(&Selector::parse(selector).ok()?).next()?);
    (!value.is_empty()).then_some(value)
}

fn text(element: ElementRef<'_>) -> String {
    element
        .text()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

fn amount(value: &str) -> Option<f64> {
    if !AMOUNT.is_match(value) {
        return None;
    }
    let amount = value.replace(',', "").parse::<f64>().ok()?;
    (amount.is_finite() && amount > 0.).then_some(amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: &str = include_str!("../../tests/fixtures/philgeps/open_search.html");
    const ABSTRACT: &str = include_str!("../../tests/fixtures/philgeps/bid_abstract.html");
    const AWARDS: &str = include_str!("../../tests/fixtures/philgeps/recent_awards.html");
    const CATEGORIES: &str = include_str!("../../tests/fixtures/philgeps/category_index.html");

    #[test]
    fn open_search_links_to_abstracts_with_approved_budgets() {
        let (rows_listed, links) = open_links(OPEN, &page(OPEN_LIST)).unwrap();
        assert_eq!(rows_listed, 2);
        assert_eq!(links.len(), 2);
        let detail = &links[0];
        let reference = identifier(detail, "refID").unwrap();
        let notice = parse_opportunity(ABSTRACT, detail, &reference).unwrap();

        assert_eq!(notice["notice_id"], "13141219");
        assert_eq!(
            notice["title"],
            "Procurement of Data Logger EMB-NCR-NCB-GOODS-2026-07-20-006"
        );
        assert_eq!(
            notice["agency"],
            "ENVIRONMENTAL MANAGEMENT BUREAU - NCR, DENR"
        );
        assert_eq!(notice["procurement_method"], "Public Bidding");
        assert_eq!(notice["abc_amount"], 2_181_000.);
        assert_eq!(notice["source_url"], detail.as_str());
        assert!(notice.get("procurement_law").is_none());
        assert!(notice.get("contract_amount").is_none());
        assert!(parse_opportunity(ABSTRACT, &links[1], "12067503").is_none());
    }

    #[test]
    fn awards_use_notice_award_and_line_ids_instead_of_row_numbers() {
        let notices = parse_awards(AWARDS, &page(AWARD_LIST)).unwrap().notices;
        assert_eq!(notices.len(), 2);
        let award = &notices[0];
        assert_eq!(award["notice_id"], "13233227");
        assert_eq!(award["award_id"], "6295591");
        assert_eq!(award["line_item_id"], "1");
        assert_eq!(award["contract_id"], "13233227-award-6295591-1");
        assert_eq!(award["title"], "GASKET RUBBER");
        assert_eq!(award["contract_amount"], 201_785.72);
        for not_shown in [
            "abc_amount",
            "procurement_method",
            "procurement_law",
            "agency",
        ] {
            assert!(award.get(not_shown).is_none());
        }
    }

    #[test]
    fn category_counts_and_error_pages_are_not_notices() {
        let error = r#"<title>Information Page</title><span id="ErrorDetailLabel">Transaction cannot be completed at this time.</span>"#;
        for html in [CATEGORIES, error] {
            assert!(open_links(html, &page(OPEN_LIST)).is_none());
            assert!(parse_awards(html, &page(AWARD_LIST)).is_none());
        }
    }

    #[test]
    fn incomplete_or_invalid_money_fields_count_as_unreadable_awards() {
        for value in ["0.00", "1,23.45", "123 USD", ""] {
            let feed =
                parse_awards(&AWARDS.replace("201,785.72", value), &page(AWARD_LIST)).unwrap();
            assert_eq!(feed.notices.len(), 1);
            assert_eq!(feed.coverage().rows_unreadable, 1);
        }
    }

    #[tokio::test]
    async fn opportunity_coverage_tells_unreadable_rows_apart_from_the_detail_limit() {
        let extra_rows = (0..MAX_OPEN_ABSTRACTS)
            .map(|i| format!(r#"<tr class="GridItem"><td></td><td></td><td></td><td><a href="{BID_ABSTRACT}?refID={i}">Extra notice</a></td></tr>"#))
            .collect::<String>();
        let html = OPEN.replace(
            "</table>",
            &format!(r#"{extra_rows}<tr class="GridItem"><td>Broken listing row</td></tr><tr><td>Pager</td></tr></table>"#),
        );
        let feed = read_opportunities(&html, &page(OPEN_LIST), |url| async move {
            let reference = identifier(&url, "refID")?;
            parse_opportunity(ABSTRACT, &url, &reference)
                .or_else(|| (reference != "12067503").then(|| json!({"notice_id": reference})))
        })
        .await
        .unwrap();
        assert_eq!(feed.coverage().rows_listed, MAX_OPEN_ABSTRACTS + 3);
        assert_eq!(feed.coverage().notices_loaded, MAX_OPEN_ABSTRACTS - 1);
        assert_eq!(feed.coverage().rows_unreadable, 2);
        assert_eq!(feed.coverage().details_not_requested, 2);
    }
}
