//! BluePages free-priced research skills adapter.
//!
//! Skills are discovered from `https://www.bluepages.ai/api/v1/capabilities` and cached in
//! `docs/bluepages-free-skills.json`. The worker calls the keyless `/api/v1/invoke/<slug>` URL
//! and never sends payment headers. A 402 or a listing-token refusal is recorded as a skipped
//! paid skill, not paid and not treated as a result.

use super::{clip, first_string, make_item, url_encode};
use crate::config::bluepages_skills;
use crate::http::Client;
use crate::models::{Item, SourceOutcome};
use serde_json::{json, Value};

/// Build the invoke payload for a cached skill from the topic.
pub fn payload_for(slug: &str, query: &str, n: usize) -> Option<Value> {
    match slug {
        "arxiv-search" => Some(json!({"query": query, "maxResults": n})),
        "wikipedia-summary" => Some(json!({"title": query})),
        "open-library-search" => Some(json!({"q": query, "limit": n})),
        _ => None,
    }
}

fn unwrap_data(v: &Value) -> &Value {
    for key in ["data", "result", "output"] {
        if let Some(inner) = v.get(key) {
            if inner.is_object() || inner.is_array() {
                if let Some(err) = inner.get("error") {
                    if err.is_string() {
                        return v;
                    }
                }
                return inner;
            }
        }
    }
    v
}

/// Parse a BluePages success payload into items for the given skill slug.
pub fn parse_response(slug: &str, body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("bluepages JSON: {e}"))?;
    let root = unwrap_data(&v);
    let mut items = Vec::new();
    // arXiv-shaped payload.
    if let Some(papers) = root.get("papers").and_then(|p| p.as_array()) {
        for p in papers.iter().take(n) {
            let title = first_string(p, &["title"]);
            if title.is_empty() {
                continue;
            }
            let id = first_string(p, &["url", "id", "link", "pdf_url"]);
            let url = if id.is_empty() { format!("https://arxiv.org/abs/{}", url_encode(&title)) } else { id };
            let summary = first_string(p, &["summary", "abstract", "description"]);
            let authors = match p.get("authors") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(|x| {
                        x.as_str()
                            .map(str::to_string)
                            .or_else(|| x.get("name").and_then(|n| n.as_str()).map(str::to_string))
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            let published = first_string(p, &["published", "published_date", "date"]);
            items.push(make_item(
                "bluepages",
                &title,
                &url,
                p.get("doi").and_then(|d| d.as_str()),
                &summary,
                if published.is_empty() { None } else { Some(&published) },
                if authors.is_empty() { None } else { Some(format!("Authors: {authors}")) },
            ));
        }
        return Ok(items);
    }
    // Wikipedia-summary shaped payload.
    if slug == "wikipedia-summary" && root.get("extract").is_some() {
        let title = first_string(root, &["title"]);
        if title.is_empty() {
            return Ok(items);
        }
        let summary = first_string(root, &["extract"]);
        let url = {
            let u = first_string(root, &["pageurl", "url"]);
            if u.is_empty() {
                format!("https://en.wikipedia.org/wiki/{}", url_encode(&title.replace(' ', "_")))
            } else {
                u
            }
        };
        items.push(make_item(
            "bluepages",
            &title,
            &url,
            None,
            &summary,
            None,
            Some("via BluePages wikipedia-summary".into()),
        ));
        return Ok(items);
    }
    // Generic list payloads.
    for key in ["results", "docs", "items", "works"] {
        if let Some(arr) = root.get(key).and_then(|x| x.as_array()) {
            for it in arr.iter().take(n) {
                let title = first_string(it, &["title", "name", "key", "id"]);
                if title.is_empty() {
                    continue;
                }
                let url = first_string(it, &["url", "link", "html_url", "self"]);
                let summary = first_string(it, &["summary", "abstract", "description", "excerpt", "snippet"]);
                let published = first_string(it, &["published", "date", "first_publish_year"]);
                items.push(make_item(
                    "bluepages",
                    &title,
                    &url,
                    it.get("doi").and_then(|d| d.as_str()),
                    &summary,
                    if published.is_empty() { None } else { Some(&published) },
                    None,
                ));
            }
            return Ok(items);
        }
    }
    Ok(items)
}

fn error_message(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    let pick = |path: &[&str]| -> Option<String> {
        let mut cur = &v;
        for p in path {
            cur = cur.get(*p)?;
        }
        cur.as_str().map(str::to_string)
    };
    let mut parts: Vec<String> = Vec::new();
    if let Some(e) = pick(&["error"]).or_else(|| pick(&["error", "message"])) {
        parts.push(e);
    }
    if let Some(m) = pick(&["message"]) {
        if !parts.iter().any(|p| p == &m) {
            parts.push(m);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(": "))
    }
}

fn looks_like_payment_refusal(err: &str) -> bool {
    let l = err.to_lowercase();
    l.contains("listing") || l.contains("payment") || l.contains("x402") || l.contains("price") || l.contains("paid")
}

/// Search BluePages free-priced skills. Never sends payment headers; skips paid refusals.
pub fn search(query: &str, n: usize, client: &Client) -> SourceOutcome {
    let skills = bluepages_skills();
    let mut items: Vec<Item> = Vec::new();
    let mut skipped_paid: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut tried = 0u32;

    for skill in &skills {
        let Some(payload) = payload_for(&skill.slug, query, n) else {
            continue;
        };
        tried += 1;
        if let Some(body) = client
            .fixture(&format!("bluepages_{}.json", skill.slug))
            .or_else(|| client.fixture("bluepages_invoke.json"))
        {
            if let Some(err) = error_message(&body) {
                if looks_like_payment_refusal(&err) {
                    skipped_paid.push(format!("{}: {} (skipped; never pays)", skill.slug, clip(&err, 160)));
                } else {
                    errors.push(format!("{}: {}", skill.slug, clip(&err, 160)));
                }
                continue;
            }
            match parse_response(&skill.slug, &body, n) {
                Ok(mut parsed) => items.append(&mut parsed),
                Err(e) => errors.push(format!("{}: {}", skill.slug, clip(&e, 160))),
            }
            continue;
        }
        // The cached invoke URL is the keyless public route. No payment headers, ever.
        let url = format!("https://www.bluepages.ai/api/v1/invoke/{}", skill.slug);
        match client.post_json(&url, &payload, &[]) {
            Ok(resp) => {
                if resp.status == 402 || resp.payment_required.is_some() {
                    skipped_paid.push(format!("{}: x402 payment required (HTTP 402); skipped", skill.slug));
                    continue;
                }
                if let Some(err) = error_message(&resp.body) {
                    if looks_like_payment_refusal(&err) || resp.status == 403 {
                        skipped_paid.push(format!(
                            "{}: {} (HTTP {}; skipped, never pays)",
                            skill.slug,
                            clip(&err, 160),
                            resp.status
                        ));
                    } else {
                        errors.push(format!("{}: HTTP {}: {}", skill.slug, resp.status, clip(&err, 160)));
                    }
                    continue;
                }
                if resp.status >= 400 {
                    errors.push(format!("{}: HTTP {}", skill.slug, resp.status));
                    continue;
                }
                match parse_response(&skill.slug, &resp.body, n) {
                    Ok(mut parsed) => items.append(&mut parsed),
                    Err(e) => errors.push(format!("{}: {}", skill.slug, clip(&e, 160))),
                }
            }
            Err(e) => errors.push(format!("{}: {}", skill.slug, clip(&e, 160))),
        }
    }

    let ok = !items.is_empty() || (skipped_paid.is_empty() && errors.is_empty());
    let error = if items.is_empty() && !skipped_paid.is_empty() {
        Some(format!(
            "{tried} free-priced BluePages skills queried via keyless invoke; 0 items; {} required x402 payment/listing tokens and were skipped without payment",
            skipped_paid.len()
        ))
    } else if items.is_empty() && !errors.is_empty() {
        Some(errors.join(" | "))
    } else {
        None
    };
    SourceOutcome { source: "bluepages".into(), ok, count: items.len(), error, skipped_paid, notes: errors, items }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payloads_for_query_capable_skills() {
        assert!(payload_for("arxiv-search", "q", 3).is_some());
        assert!(payload_for("wikipedia-summary", "q", 3).is_some());
        assert!(payload_for("spacex-launches", "q", 3).is_none());
    }

    #[test]
    fn parses_arxiv_shaped_response() {
        let body = r#"{"papers":[{"title":"Free Agentic Research","summary":"An abstract.","url":"https://arxiv.org/abs/2501.1","authors":["A","B"],"published":"2025-01-01"}],"totalResults":1}"#;
        let items = parse_response("arxiv-search", body, 3).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].source, "bluepages");
        assert_eq!(items[0].url, "https://arxiv.org/abs/2501.1");
        assert!(items[0].extra.as_ref().unwrap().contains("Authors: A, B"));
    }

    #[test]
    fn parses_wikipedia_summary_and_refusal() {
        let body = r#"{"title":"Agentic AI","extract":"Agents plan and act."}"#;
        let items = parse_response("wikipedia-summary", body, 3).unwrap();
        assert_eq!(items[0].title, "Agentic AI");
        assert!(items[0].url.contains("Agentic_AI"));
        let err = error_message(
            r#"{"error":"Skill not found","message":"No $5 paid listing found: listingPurchaseRequired"}"#,
        )
        .unwrap();
        assert!(looks_like_payment_refusal(&err));
    }
}
