//! arXiv Atom API adapter.

use super::{clip, finish, make_item, unescape_entities, url_encode};
use crate::http::Client;
use crate::models::SourceOutcome;

/// Parse an arXiv Atom feed into items.
pub fn parse_feed(xml: &str, n: usize) -> Vec<crate::models::Item> {
    let mut items = Vec::new();
    for entry in xml.split("<entry").skip(1).take(n) {
        let entry = entry.split("</entry>").next().unwrap_or(entry);
        let title = tag_text(entry, "title");
        let summary = tag_text(entry, "summary");
        let id = tag_text(entry, "id");
        let published = tag_text(entry, "published");
        let doi = tag_text(entry, "arxiv:doi");
        let authors: Vec<String> = entry
            .split("<author")
            .skip(1)
            .filter_map(|a| {
                let name = tag_text(a, "name");
                if name.is_empty() {
                    None
                } else {
                    Some(name)
                }
            })
            .collect();
        if title.is_empty() {
            continue;
        }
        let url = if id.is_empty() { format!("https://arxiv.org/abs/{}", url_encode(&title)) } else { id };
        let extra = if authors.is_empty() { None } else { Some(format!("Authors: {}", authors.join(", "))) };
        items.push(make_item(
            "arxiv",
            &title,
            &url,
            if doi.is_empty() { None } else { Some(&doi) },
            &summary,
            if published.is_empty() { None } else { Some(&published) },
            extra,
        ));
    }
    items
}

/// Extract text of the first `<tag ...>...</tag>` inside `s`.
fn tag_text(s: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let Some(start) = s.find(&open) else {
        return String::new();
    };
    let rest = &s[start + open.len()..];
    let Some(gt) = rest.find('>') else {
        return String::new();
    };
    let after = &rest[gt + 1..];
    let close = format!("</{tag}>");
    let Some(end) = after.find(&close) else {
        return String::new();
    };
    let raw = &after[..end];
    let raw = raw.trim().strip_prefix("<![CDATA[").and_then(|r| r.strip_suffix("]]>")).unwrap_or(raw);
    clip(&unescape_entities(raw), 1500)
}

/// Live arXiv search.
pub fn search(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(xml) = client.fixture("arxiv.xml") {
        return outcome_from(parse_feed(&xml, n));
    }
    let url = format!(
        "https://export.arxiv.org/api/query?search_query=all:{}&start=0&max_results={}&sortBy=relevance",
        url_encode(query),
        n
    );
    match client.get_text(&url) {
        Ok(xml) => outcome_from(parse_feed(&xml, n)),
        Err(e) => SourceOutcome { source: "arxiv".into(), ok: false, count: 0, error: Some(e), ..Default::default() },
    }
}

fn outcome_from(items: Vec<crate::models::Item>) -> SourceOutcome {
    let count = items.len();
    finish(SourceOutcome { source: "arxiv".into(), ok: true, count, items, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_atom_entry() {
        let xml = r#"<?xml version="1.0"?><feed><entry>
        <id>http://arxiv.org/abs/2412.00001v1</id><published>2024-12-01T00:00:00Z</published>
        <title>Agentic Research &amp; Free Tools</title>
        <summary>We study free research agents.
        They cite sources.</summary>
        <author><name>A. One</name></author><author><name>B. Two</name></author>
        <arxiv:doi>10.1000/ABC</arxiv:doi>
        </entry></feed>"#;
        let items = parse_feed(xml, 3);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Agentic Research & Free Tools");
        assert_eq!(items[0].doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(items[0].url, "http://arxiv.org/abs/2412.00001v1");
        assert!(items[0].summary.contains("free research agents"));
        assert_eq!(items[0].extra.as_deref(), Some("Authors: A. One, B. Two"));
    }
}
