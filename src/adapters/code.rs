//! Hugging Face and GitHub adapters.

use super::{clip, first_string, make_item};
use crate::http::Client;
use crate::models::{Item, SourceOutcome};
use serde_json::Value;

fn fail(source: &str, err: String) -> SourceOutcome {
    SourceOutcome { source: source.into(), ok: false, count: 0, error: Some(err), ..Default::default() }
}

fn ok_outcome(source: &str, items: Vec<Item>) -> SourceOutcome {
    let count = items.len();
    SourceOutcome { source: source.into(), ok: true, count, items, ..Default::default() }
}

/// Drop a leading YAML front-matter block (`---` ... `---`) from a README.
pub fn strip_front_matter(md: &str) -> &str {
    let t = md.trim_start();
    if let Some(rest) = t.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            return rest[end + 4..].trim_start();
        }
    }
    t
}

// ------------------------------------------------------------ Hugging Face

/// Parse the Hugging Face models search JSON.
pub fn parse_huggingface(body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("huggingface JSON: {e}"))?;
    if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
        return Err(format!("huggingface error: {err}"));
    }
    let arr = v.as_array().ok_or_else(|| "huggingface response is not an array".to_string())?;
    let mut items = Vec::new();
    for m in arr.iter().take(n) {
        let id = first_string(m, &["id", "modelId"]);
        if id.is_empty() {
            continue;
        }
        let downloads = m.get("downloads").and_then(|d| d.as_u64());
        let likes = m.get("likes").and_then(|d| d.as_u64());
        let pipeline = first_string(m, &["pipeline_tag"]);
        let tags: Vec<String> = m
            .get("tags")
            .and_then(|t| t.as_array())
            .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).take(8).collect())
            .unwrap_or_default();
        let mut bits = Vec::new();
        if !pipeline.is_empty() {
            bits.push(format!("pipeline: {pipeline}"));
        }
        if let Some(d) = downloads {
            bits.push(format!("downloads: {d}"));
        }
        if let Some(l) = likes {
            bits.push(format!("likes: {l}"));
        }
        if !tags.is_empty() {
            bits.push(format!("tags: {}", tags.join(", ")));
        }
        let summary = format!("Hugging Face model {id}. {}", bits.join("; "));
        let published = first_string(m, &["lastModified", "createdAt"]);
        items.push(make_item(
            "huggingface",
            &id,
            &format!("https://huggingface.co/{id}"),
            None,
            &summary,
            if published.is_empty() { None } else { Some(&published) },
            if bits.is_empty() { None } else { Some(bits.join("; ")) },
        ));
    }
    Ok(items)
}

/// Candidate queries for the Hugging Face model search. The API matches every term, so a long
/// topic phrase often returns `[]`; shorter keyword subsets recover useful models.
pub fn hf_query_candidates(query: &str) -> Vec<String> {
    const STOP: &[&str] =
        &["free", "the", "and", "for", "with", "from", "methods", "method", "useful", "building", "build"];
    let mut out: Vec<String> = Vec::new();
    let mut push = |q: String| {
        let t = q.trim().to_string();
        if !t.is_empty() && !out.iter().any(|x| x == &t) {
            out.push(t);
        }
    };
    push(query.to_string());
    let words: Vec<&str> = query.split_whitespace().collect();
    let filtered: Vec<&str> = words.iter().copied().filter(|w| !STOP.contains(&w.to_lowercase().as_str())).collect();
    if !filtered.is_empty() {
        push(filtered.join(" "));
        let mut by_len = filtered.clone();
        by_len.sort_by_key(|w| std::cmp::Reverse(w.len()));
        push(by_len.iter().take(2).copied().collect::<Vec<_>>().join(" "));
        push(by_len[0].to_string());
    }
    out
}

pub fn search_huggingface(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(body) = client.fixture("huggingface.json") {
        let mut items = match parse_huggingface(&body, n) {
            Ok(items) => items,
            Err(e) => return fail("huggingface", e),
        };
        if let Some(readme) = client.fixture("huggingface_readme.md") {
            enrich_with_readme(&mut items, &readme);
        }
        return ok_outcome("huggingface", items);
    }
    let mut items: Vec<Item> = Vec::new();
    let mut last_error: Option<String> = None;
    let mut used_query = String::new();
    for candidate in hf_query_candidates(query) {
        let url = format!(
            "https://huggingface.co/api/models?search={}&limit={}&sort=downloads&direction=-1",
            super::url_encode(&candidate),
            n
        );
        match client.get_text(&url).and_then(|b| parse_huggingface(&b, n)) {
            Ok(found) => {
                if !found.is_empty() {
                    items = found;
                    used_query = candidate;
                    break;
                }
            }
            Err(e) => last_error = Some(e),
        }
    }
    if items.is_empty() {
        if let Some(e) = last_error {
            return fail("huggingface", e);
        }
    } else if used_query != query {
        for item in &mut items {
            item.extra = Some(format!("{}; hf search: {used_query}", item.extra.clone().unwrap_or_default()));
        }
    }
    for item in &mut items {
        let readme_url = format!("{}/raw/main/README.md", item.url);
        if let Ok(md) = client.get_text(&readme_url) {
            let text = strip_front_matter(&md);
            if !text.trim().is_empty() {
                item.summary =
                    clip(&format!("{} {}", item.summary, strip_markdown(text)), crate::config::MAX_SUMMARY_CHARS);
            }
        }
    }
    ok_outcome("huggingface", items)
}

fn enrich_with_readme(items: &mut [Item], readme: &str) {
    let text = strip_markdown(strip_front_matter(readme));
    for item in items {
        item.summary = clip(&format!("{} {}", item.summary, text), crate::config::MAX_SUMMARY_CHARS);
    }
}

/// Strip common markdown markup to plain text.
pub fn strip_markdown(md: &str) -> String {
    md.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .map(|l| l.trim_start_matches('#').trim_start_matches('>').trim())
        .collect::<Vec<_>>()
        .join(" ")
}

// ----------------------------------------------------------------- GitHub

/// Parse GitHub repository search JSON.
pub fn parse_github(body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("github JSON: {e}"))?;
    if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
        if v.get("items").is_none() {
            return Err(format!("github error: {msg}"));
        }
    }
    let arr =
        v.get("items").and_then(|i| i.as_array()).ok_or_else(|| "github response has no items array".to_string())?;
    let mut items = Vec::new();
    for r in arr.iter().take(n) {
        let full = first_string(r, &["full_name", "name"]);
        if full.is_empty() {
            continue;
        }
        let url = {
            let u = first_string(r, &["html_url"]);
            if u.is_empty() {
                format!("https://github.com/{full}")
            } else {
                u
            }
        };
        let desc = first_string(r, &["description"]);
        let stars = r.get("stargazers_count").and_then(|s| s.as_u64());
        let lang = first_string(r, &["language"]);
        let pushed = first_string(r, &["pushed_at", "updated_at"]);
        let topics: Vec<String> = r
            .get("topics")
            .and_then(|t| t.as_array())
            .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).take(8).collect())
            .unwrap_or_default();
        let mut bits = Vec::new();
        if !lang.is_empty() {
            bits.push(format!("language: {lang}"));
        }
        if let Some(s) = stars {
            bits.push(format!("stars: {s}"));
        }
        if !topics.is_empty() {
            bits.push(format!("topics: {}", topics.join(", ")));
        }
        let summary = if desc.is_empty() {
            format!("GitHub repository {full}. {}", bits.join("; "))
        } else {
            format!("{desc} ({})", bits.join("; "))
        };
        items.push(make_item(
            "github",
            &full,
            &url,
            None,
            &summary,
            if pushed.is_empty() { None } else { Some(&pushed) },
            if bits.is_empty() { None } else { Some(bits.join("; ")) },
        ));
    }
    Ok(items)
}

pub fn search_github(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(body) = client.fixture("github.json") {
        let mut items = match parse_github(&body, n) {
            Ok(items) => items,
            Err(e) => return fail("github", e),
        };
        if let Some(readme) = client.fixture("github_readme.md") {
            enrich_with_readme(&mut items, &readme);
        }
        return ok_outcome("github", items);
    }
    let q = format!("{query} in:name,description,readme");
    let url = format!(
        "https://api.github.com/search/repositories?q={}&sort=stars&order=desc&per_page={}",
        super::url_encode(&q),
        n
    );
    let mut headers: Vec<(String, String)> = vec![
        ("Accept".into(), "application/vnd.github+json".into()),
        ("X-GitHub-Api-Version".into(), "2022-11-28".into()),
    ];
    if let Ok(tok) = std::env::var("GITHUB_TOKEN") {
        if !tok.trim().is_empty() {
            headers.push(("Authorization".into(), format!("Bearer {}", tok.trim())));
        }
    }
    let h_refs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let body = match client.get_json_with_headers(&url, &h_refs) {
        Ok(b) => b,
        Err(e) => return fail("github", e),
    };
    let mut items = match parse_github(&body, n) {
        Ok(items) => items,
        Err(e) => return fail("github", e),
    };
    for item in &mut items {
        let full = item.title.clone();
        // `HEAD` resolves to the repository's default branch on raw.githubusercontent.com.
        let readme_url = format!("https://raw.githubusercontent.com/{full}/HEAD/README.md");
        if let Ok(md) = client.get_text(&readme_url) {
            let text = strip_markdown(&md);
            if !text.trim().is_empty() {
                item.summary = clip(&format!("{} {}", item.summary, text), crate::config::MAX_SUMMARY_CHARS);
            }
        }
    }
    ok_outcome("github", items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hf_candidates_shorten_long_topic_queries() {
        let c = hf_query_candidates("free agentic research methods");
        assert_eq!(c[0], "free agentic research methods");
        assert!(c.iter().any(|q| q == "agentic research"));
        let c2 = hf_query_candidates("local small model distillation");
        assert!(c2.iter().any(|q| q == "distillation"));
    }

    #[test]
    fn huggingface_parse() {
        let body = r#"[{"id":"org/model","downloads":123,"likes":4,"pipeline_tag":"text-generation","tags":["a","b"],"lastModified":"2025-01-01"}]"#;
        let items = parse_huggingface(body, 3).unwrap();
        assert_eq!(items[0].url, "https://huggingface.co/org/model");
        assert!(items[0].summary.contains("downloads: 123"));
        assert!(items[0].summary.contains("pipeline: text-generation"));
    }

    #[test]
    fn github_parse_and_errors() {
        let body = r#"{"items":[{"full_name":"a/b","html_url":"https://github.com/a/b","description":"Useful repo","stargazers_count":42,"language":"Rust","pushed_at":"2025-02-02","topics":["agents"]}]}"#;
        let items = parse_github(body, 3).unwrap();
        assert_eq!(items[0].title, "a/b");
        assert!(items[0].summary.contains("stars: 42"));
        let err = parse_github(r#"{"message":"API rate limit exceeded"}"#, 1).unwrap_err();
        assert!(err.contains("rate limit"));
    }

    #[test]
    fn strip_front_matter_and_markdown() {
        let md = "---\ntitle: x\n---\n# Heading\n\nBody text";
        assert_eq!(strip_markdown(strip_front_matter(md)), "Heading Body text");
    }
}
