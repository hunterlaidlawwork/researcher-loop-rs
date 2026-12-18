//! Wikipedia adapter using the free MediaWiki search API.

use super::{first_string, make_item, strip_tags, url_encode};
use crate::http::Client;
use crate::models::{Item, SourceOutcome};
use serde_json::Value;

/// Parse a MediaWiki `list=search` JSON response.
pub fn parse_search(body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("wikipedia JSON: {e}"))?;
    let arr = v
        .get("query")
        .and_then(|q| q.get("search"))
        .and_then(|s| s.as_array())
        .ok_or_else(|| "wikipedia response has no query.search array".to_string())?;
    let mut items = Vec::new();
    for r in arr.iter().take(n) {
        let title = first_string(r, &["title"]);
        if title.is_empty() {
            continue;
        }
        let snippet = strip_tags(&first_string(r, &["snippet"]));
        let url = format!("https://en.wikipedia.org/wiki/{}", url_encode(&title.replace(' ', "_")));
        let ts = first_string(r, &["timestamp"]);
        items.push(make_item(
            "wikipedia",
            &title,
            &url,
            None,
            &snippet,
            if ts.is_empty() { None } else { Some(&ts) },
            r.get("size").and_then(|s| s.as_u64()).map(|s| format!("bytes: {s}")),
        ));
    }
    Ok(items)
}

pub fn search(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(body) = client.fixture("wikipedia.json") {
        return match parse_search(&body, n) {
            Ok(items) => {
                let count = items.len();
                SourceOutcome { source: "wikipedia".into(), ok: true, count, items, ..Default::default() }
            }
            Err(e) => fail(e),
        };
    }
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit={}&format=json&utf8=1",
        url_encode(query),
        n
    );
    match client.get_text(&url).and_then(|b| parse_search(&b, n)) {
        Ok(items) => {
            let count = items.len();
            SourceOutcome { source: "wikipedia".into(), ok: true, count, items, ..Default::default() }
        }
        Err(e) => fail(e),
    }
}

fn fail(err: String) -> SourceOutcome {
    SourceOutcome { source: "wikipedia".into(), ok: false, count: 0, error: Some(err), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_results() {
        let body = r#"{"query":{"search":[{"title":"Agentic AI","snippet":"<span class=\"searchmatch\">Agentic</span> systems &amp; tools","timestamp":"2025-01-01T00:00:00Z","size":1234}]}}"#;
        let items = parse_search(body, 2).unwrap();
        assert_eq!(items[0].title, "Agentic AI");
        assert_eq!(items[0].summary, "Agentic systems & tools");
        assert_eq!(items[0].url, "https://en.wikipedia.org/wiki/Agentic_AI");
    }
}
