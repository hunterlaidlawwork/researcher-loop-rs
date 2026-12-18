//! Source adapters. Every adapter uses a free, keyless public API (or an optional key from the
//! environment for GitHub/BluePages listing tokens, which this tool never supplies).
//! Parsers are pure functions so tests run entirely on fixtures with no network.

pub mod arxiv;
pub mod bluepages;
pub mod code;
pub mod scholarly;
pub mod wiki;

use crate::http::Client;
use crate::models::{Item, SourceOutcome};

/// Collapse all whitespace to single spaces and trim, bounded by `max` characters.
pub fn clip(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Remove HTML/XML tags and decode common entities.
pub fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    unescape_entities(&out)
}

/// Decode common XML/HTML entities.
pub fn unescape_entities(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Percent-encode a query for URL parameters.
pub fn url_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// Build a final outcome, stamping ids/dedupe keys and clipping summaries.
pub fn finish(mut outcome: SourceOutcome) -> SourceOutcome {
    for item in &mut outcome.items {
        item.summary = clip(&item.summary, crate::config::MAX_SUMMARY_CHARS);
        crate::dedupe::stamp(item);
    }
    outcome.count = outcome.items.len();
    outcome
}

/// Helpers for generic JSON arrays where items have flexible shapes.
pub fn first_string(v: &serde_json::Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            if !s.trim().is_empty() {
                return s.trim().to_string();
            }
        }
    }
    String::new()
}

/// Compare two items' title similarity for simple relevance ordering fallback (unused by default).
pub fn make_item(
    source: &str,
    title: &str,
    url: &str,
    doi: Option<&str>,
    summary: &str,
    published: Option<&str>,
    extra: Option<String>,
) -> Item {
    Item {
        source: source.to_string(),
        title: clip(title, 300),
        url: url.trim().to_string(),
        doi: doi.map(crate::dedupe::normalize_doi).filter(|d| !d.is_empty()),
        summary: clip(summary, crate::config::MAX_SUMMARY_CHARS),
        published: published.map(str::to_string).filter(|s| !s.is_empty()),
        extra,
        dedupe_key: String::new(),
        id: String::new(),
    }
}

/// Dispatch one source search. Best-effort: errors come back in the outcome, never panic.
pub fn search(source: &str, query: &str, n: usize, client: &Client) -> SourceOutcome {
    let outcome = match source {
        "arxiv" => arxiv::search(query, n, client),
        "openalex" => scholarly::search_openalex(query, n, client),
        "semanticscholar" => scholarly::search_semanticscholar(query, n, client),
        "crossref" => scholarly::search_crossref(query, n, client),
        "pubmed" => scholarly::search_pubmed(query, n, client),
        "huggingface" => code::search_huggingface(query, n, client),
        "github" => code::search_github(query, n, client),
        "wikipedia" => wiki::search(query, n, client),
        "bluepages" => bluepages::search(query, n, client),
        other => SourceOutcome {
            source: other.to_string(),
            ok: false,
            count: 0,
            error: Some(format!("unknown source: {other}")),
            ..Default::default()
        },
    };
    finish(outcome)
}
