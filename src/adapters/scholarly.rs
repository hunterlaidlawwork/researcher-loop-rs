//! OpenAlex, Semantic Scholar, Crossref and PubMed adapters.

use super::{first_string, make_item, strip_tags, url_encode};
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

// ---------------------------------------------------------------- OpenAlex

/// Rebuild an OpenAlex abstract from the inverted index.
pub fn rebuild_abstract(v: &Value) -> String {
    let Some(map) = v.as_object() else {
        return String::new();
    };
    let mut pairs: Vec<(usize, &str)> = Vec::new();
    for (word, positions) in map {
        if let Some(arr) = positions.as_array() {
            for p in arr {
                if let Some(idx) = p.as_u64() {
                    if let Ok(i) = usize::try_from(idx) {
                        pairs.push((i, word.as_str()));
                    }
                }
            }
        }
    }
    pairs.sort_by_key(|(i, _)| *i);
    pairs.iter().map(|(_, w)| *w).collect::<Vec<_>>().join(" ")
}

/// Parse OpenAlex `works` JSON.
pub fn parse_openalex(body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("openalex JSON: {e}"))?;
    let results = v
        .get("results")
        .and_then(|r| r.as_array())
        .ok_or_else(|| "openalex response has no results array".to_string())?;
    let mut items = Vec::new();
    for w in results.iter().take(n) {
        let title = first_string(w, &["title", "display_name"]);
        if title.is_empty() {
            continue;
        }
        let id = first_string(w, &["id"]);
        let doi_raw = first_string(w, &["doi"]);
        let url = if !id.is_empty() {
            id.clone()
        } else if !doi_raw.is_empty() {
            doi_raw.clone()
        } else {
            continue;
        };
        let summary =
            w.get("abstract_inverted_index").filter(|x| !x.is_null()).map(rebuild_abstract).unwrap_or_default();
        let published = first_string(w, &["publication_date"]);
        let authors: Vec<String> = w
            .get("authorships")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        a.get("author").and_then(|x| x.get("display_name")).and_then(|x| x.as_str()).map(str::to_string)
                    })
                    .take(6)
                    .collect()
            })
            .unwrap_or_default();
        let mut extra = String::new();
        if !authors.is_empty() {
            extra.push_str(&format!("Authors: {}", authors.join(", ")));
        }
        let cited = w.get("cited_by_count").and_then(|x| x.as_u64());
        if let Some(c) = cited {
            if !extra.is_empty() {
                extra.push_str("; ");
            }
            extra.push_str(&format!("Cited by {c}"));
        }
        let venue = w
            .get("primary_location")
            .and_then(|l| l.get("source"))
            .and_then(|s| s.get("display_name"))
            .and_then(|s| s.as_str())
            .unwrap_or("");
        if !venue.is_empty() {
            if !extra.is_empty() {
                extra.push_str("; ");
            }
            extra.push_str(venue);
        }
        items.push(make_item(
            "openalex",
            &title,
            &url,
            if doi_raw.is_empty() { None } else { Some(&doi_raw) },
            &summary,
            if published.is_empty() { None } else { Some(&published) },
            if extra.is_empty() { None } else { Some(extra) },
        ));
    }
    Ok(items)
}

pub fn search_openalex(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(body) = client.fixture("openalex.json") {
        return match parse_openalex(&body, n) {
            Ok(items) => ok_outcome("openalex", items),
            Err(e) => fail("openalex", e),
        };
    }
    let url = format!("https://api.openalex.org/works?search={}&per-page={}", url_encode(query), n);
    match client.get_text(&url).and_then(|b| parse_openalex(&b, n)) {
        Ok(items) => ok_outcome("openalex", items),
        Err(e) => fail("openalex", e),
    }
}

// ------------------------------------------------------ Semantic Scholar

/// Parse Semantic Scholar Graph `paper/search` JSON.
pub fn parse_semanticscholar(body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("semanticscholar JSON: {e}"))?;
    if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
        return Err(format!("semanticscholar error: {err}"));
    }
    let data = v
        .get("data")
        .and_then(|d| d.as_array())
        .ok_or_else(|| "semanticscholar response has no data array".to_string())?;
    let mut items = Vec::new();
    for p in data.iter().take(n) {
        let title = first_string(p, &["title"]);
        if title.is_empty() {
            continue;
        }
        let paper_id = first_string(p, &["paperId"]);
        let url = {
            let direct = first_string(p, &["url"]);
            if !direct.is_empty() {
                direct
            } else if !paper_id.is_empty() {
                format!("https://www.semanticscholar.org/paper/{paper_id}")
            } else {
                continue;
            }
        };
        let doi = p.get("externalIds").and_then(|e| e.get("DOI")).and_then(|d| d.as_str()).map(str::to_string);
        let summary = first_string(p, &["abstract"]);
        let year = p.get("year").and_then(|y| y.as_i64()).map(|y| y.to_string());
        let authors: Vec<String> = p
            .get("authors")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter().filter_map(|a| a.get("name").and_then(|x| x.as_str()).map(str::to_string)).take(6).collect()
            })
            .unwrap_or_default();
        let mut extra = Vec::new();
        if !authors.is_empty() {
            extra.push(format!("Authors: {}", authors.join(", ")));
        }
        let venue = first_string(p, &["venue"]);
        if !venue.is_empty() {
            extra.push(venue);
        }
        items.push(make_item(
            "semanticscholar",
            &title,
            &url,
            doi.as_deref(),
            &summary,
            year.as_deref(),
            if extra.is_empty() { None } else { Some(extra.join("; ")) },
        ));
    }
    Ok(items)
}

pub fn search_semanticscholar(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(body) = client.fixture("semanticscholar.json") {
        return match parse_semanticscholar(&body, n) {
            Ok(items) => ok_outcome("semanticscholar", items),
            Err(e) => fail("semanticscholar", e),
        };
    }
    let url = format!(
        "https://api.semanticscholar.org/graph/v1/paper/search?query={}&limit={}&fields=title,abstract,url,externalIds,year,authors,venue",
        url_encode(query),
        n
    );
    match client.get_text(&url).and_then(|b| parse_semanticscholar(&b, n)) {
        Ok(items) => ok_outcome("semanticscholar", items),
        Err(e) => fail("semanticscholar", e),
    }
}

// --------------------------------------------------------------- Crossref

/// Parse Crossref `/works` JSON.
pub fn parse_crossref(body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("crossref JSON: {e}"))?;
    let items_arr = v
        .get("message")
        .and_then(|m| m.get("items"))
        .and_then(|i| i.as_array())
        .ok_or_else(|| "crossref response has no message.items array".to_string())?;
    let mut items = Vec::new();
    for it in items_arr.iter().take(n) {
        let title = it
            .get("title")
            .and_then(|t| t.as_array())
            .and_then(|a| a.first())
            .and_then(|t| t.as_str())
            .or_else(|| it.get("title").and_then(|t| t.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let doi = first_string(it, &["DOI"]);
        let url = {
            let u = first_string(it, &["URL"]);
            if !u.is_empty() {
                u
            } else if !doi.is_empty() {
                format!("https://doi.org/{doi}")
            } else {
                continue;
            }
        };
        let abstract_raw = first_string(it, &["abstract"]);
        let summary = if abstract_raw.is_empty() { String::new() } else { strip_tags(&abstract_raw) };
        let published = date_parts(it);
        let authors: Vec<String> = it
            .get("author")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        let given = a.get("given").and_then(|g| g.as_str()).unwrap_or("");
                        let family = a.get("family").and_then(|g| g.as_str()).unwrap_or("");
                        let name = format!("{given} {family}").trim().to_string();
                        if name.is_empty() {
                            None
                        } else {
                            Some(name)
                        }
                    })
                    .take(6)
                    .collect()
            })
            .unwrap_or_default();
        let venue = it
            .get("container-title")
            .and_then(|c| c.as_array())
            .and_then(|a| a.first())
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let mut extra = Vec::new();
        if !authors.is_empty() {
            extra.push(format!("Authors: {}", authors.join(", ")));
        }
        if !venue.is_empty() {
            extra.push(venue.to_string());
        }
        items.push(make_item(
            "crossref",
            &title,
            &url,
            if doi.is_empty() { None } else { Some(&doi) },
            &summary,
            published.as_deref(),
            if extra.is_empty() { None } else { Some(extra.join("; ")) },
        ));
    }
    Ok(items)
}

fn date_parts(it: &Value) -> Option<String> {
    for key in ["published", "published-print", "published-online", "issued"] {
        let parts = it
            .get(key)
            .and_then(|p| p.get("date-parts"))
            .and_then(|d| d.as_array())
            .and_then(|a| a.first())
            .and_then(|a| a.as_array());
        if let Some(parts) = parts {
            let nums: Vec<String> = parts.iter().filter_map(|p| p.as_i64().map(|n| n.to_string())).collect();
            if !nums.is_empty() {
                return Some(nums.join("-"));
            }
        }
    }
    None
}

pub fn search_crossref(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(body) = client.fixture("crossref.json") {
        return match parse_crossref(&body, n) {
            Ok(items) => ok_outcome("crossref", items),
            Err(e) => fail("crossref", e),
        };
    }
    let url = format!(
        "https://api.crossref.org/works?query={}&rows={}&select=DOI,title,abstract,URL,published,author,container-title",
        url_encode(query),
        n
    );
    match client.get_text(&url).and_then(|b| parse_crossref(&b, n)) {
        Ok(items) => ok_outcome("crossref", items),
        Err(e) => fail("crossref", e),
    }
}

// ----------------------------------------------------------------- PubMed

/// Parse an E-utilities esearch JSON body into PMIDs.
pub fn parse_pubmed_ids(body: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("pubmed esearch JSON: {e}"))?;
    let ids = v
        .get("esearchresult")
        .and_then(|r| r.get("idlist"))
        .and_then(|l| l.as_array())
        .ok_or_else(|| "pubmed esearch response has no esearchresult.idlist".to_string())?;
    Ok(ids.iter().filter_map(|i| i.as_str().map(str::to_string)).collect())
}

/// Parse an E-utilities esummary JSON body into items.
pub fn parse_pubmed_summary(body: &str, n: usize) -> Result<Vec<Item>, String> {
    let v: Value = serde_json::from_str(body).map_err(|e| format!("pubmed esummary JSON: {e}"))?;
    let result = v.get("result").ok_or_else(|| "pubmed esummary response has no result".to_string())?;
    let uids: Vec<String> = result
        .get("uids")
        .and_then(|u| u.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let mut items = Vec::new();
    for uid in uids.into_iter().take(n) {
        let Some(rec) = result.get(&uid) else {
            continue;
        };
        let title = first_string(rec, &["title"]);
        if title.is_empty() {
            continue;
        }
        let doi = rec
            .get("articleids")
            .and_then(|a| a.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|id| id.get("idtype").and_then(|t| t.as_str()) == Some("doi"))
                    .and_then(|id| id.get("value"))
                    .and_then(|v| v.as_str())
                    .map(crate::dedupe::normalize_doi)
            })
            .filter(|d| !d.is_empty());
        let url = if let Some(d) = &doi {
            format!("https://doi.org/{d}")
        } else {
            format!("https://pubmed.ncbi.nlm.nih.gov/{uid}/")
        };
        let pubdate = first_string(rec, &["pubdate"]);
        let authors: Vec<String> = rec
            .get("authors")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter().filter_map(|a| a.get("name").and_then(|n| n.as_str()).map(str::to_string)).take(6).collect()
            })
            .unwrap_or_default();
        let journal = first_string(rec, &["fulljournalname", "source"]);
        let mut extra = vec![format!("PMID: {uid}")];
        if !authors.is_empty() {
            extra.push(format!("Authors: {}", authors.join(", ")));
        }
        if !journal.is_empty() {
            extra.push(journal);
        }
        items.push(make_item(
            "pubmed",
            &title,
            &url,
            doi.as_deref(),
            "",
            if pubdate.is_empty() { None } else { Some(&pubdate) },
            if extra.is_empty() { None } else { Some(extra.join("; ")) },
        ));
    }
    Ok(items)
}

/// Parse PubMed efetch XML abstracts into `pmid -> abstract text`.
pub fn parse_pubmed_abstracts(xml: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for block in xml.split("<PubmedArticle").skip(1) {
        let block = block.split("</PubmedArticle>").next().unwrap_or(block);
        let Some(pmid_start) = block.find("<PMID") else {
            continue;
        };
        let rest = &block[pmid_start..];
        let Some(gt) = rest.find('>') else {
            continue;
        };
        let after = &rest[gt + 1..];
        let Some(end) = after.find("</PMID>") else {
            continue;
        };
        let pmid = after[..end].trim().to_string();
        let mut abstract_text = String::new();
        for part in block.split("<AbstractText").skip(1) {
            let part = part.split("</AbstractText>").next().unwrap_or("");
            if let Some(gt2) = part.find('>') {
                let body = &part[gt2 + 1..];
                let plain = strip_tags(body).split_whitespace().collect::<Vec<_>>().join(" ");
                if !plain.is_empty() {
                    if !abstract_text.is_empty() {
                        abstract_text.push(' ');
                    }
                    abstract_text.push_str(&plain);
                }
            }
        }
        if !pmid.is_empty() && !abstract_text.is_empty() {
            out.insert(pmid, abstract_text);
        }
    }
    out
}

fn item_pmid(item: &Item) -> Option<String> {
    if let Some(extra) = &item.extra {
        if let Some(rest) = extra.strip_prefix("PMID: ") {
            let id = rest.split(';').next().unwrap_or("").trim().to_string();
            if !id.is_empty() {
                return Some(id);
            }
        }
    }
    let last = item.url.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) {
        Some(last.to_string())
    } else {
        None
    }
}

fn apply_pubmed_abstracts(items: &mut [Item], body: &str) {
    let abstracts = parse_pubmed_abstracts(body);
    for item in items {
        if let Some(pmid) = item_pmid(item) {
            if let Some(abs) = abstracts.get(&pmid) {
                item.summary = abs.clone();
            }
        }
    }
}

pub fn search_pubmed(query: &str, n: usize, client: &Client) -> SourceOutcome {
    if let Some(search_body) = client.fixture("pubmed_search.json") {
        let ids = match parse_pubmed_ids(&search_body) {
            Ok(ids) => ids,
            Err(e) => return fail("pubmed", e),
        };
        let Some(summary_body) = client.fixture("pubmed_summary.json") else {
            return fail("pubmed", "missing fixture pubmed_summary.json".into());
        };
        let mut items = match parse_pubmed_summary(&summary_body, n.min(ids.len().max(n))) {
            Ok(items) => items,
            Err(e) => return fail("pubmed", e),
        };
        if let Some(fetch_body) = client.fixture("pubmed_fetch.xml") {
            apply_pubmed_abstracts(&mut items, &fetch_body);
        }
        return ok_outcome("pubmed", items);
    }
    let esearch = format!(
        "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esearch.fcgi?db=pubmed&retmode=json&retmax={}&term={}",
        n,
        url_encode(query)
    );
    let ids = match client.get_text(&esearch).and_then(|b| parse_pubmed_ids(&b)) {
        Ok(ids) => ids,
        Err(e) => return fail("pubmed", e),
    };
    if ids.is_empty() {
        return ok_outcome("pubmed", Vec::new());
    }
    let esummary = format!(
        "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esummary.fcgi?db=pubmed&retmode=json&id={}",
        ids.join(",")
    );
    let mut items = match client.get_text(&esummary).and_then(|b| parse_pubmed_summary(&b, n)) {
        Ok(items) => items,
        Err(e) => return fail("pubmed", e),
    };
    // One more free E-utilities call fetches abstracts (esummary does not include them).
    let efetch =
        format!("https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi?db=pubmed&retmode=xml&id={}", ids.join(","));
    if let Ok(xml) = client.get_text(&efetch) {
        apply_pubmed_abstracts(&mut items, &xml);
    }
    ok_outcome("pubmed", items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openalex_rebuilds_abstract_and_fields() {
        let body = r#"{"results":[{"id":"https://openalex.org/W1","doi":"https://doi.org/10.1/AbC","title":"Free Science","publication_date":"2025-01-02","abstract_inverted_index":{"Free":[0],"science":[1],"works":[2]},"authorships":[{"author":{"display_name":"Ada"}}],"cited_by_count":7}]}"#;
        let items = parse_openalex(body, 3).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Free Science");
        assert_eq!(items[0].summary, "Free science works");
        assert_eq!(items[0].doi.as_deref(), Some("10.1/abc"));
        assert!(items[0].extra.as_deref().unwrap().contains("Cited by 7"));
    }

    #[test]
    fn semanticscholar_parses_data() {
        let body = r#"{"data":[{"paperId":"p1","title":"Agents","abstract":"An abstract","url":"https://s2.org/p1","externalIds":{"DOI":"10.2/XYZ"},"year":2024,"authors":[{"name":"B"}]}]}"#;
        let items = parse_semanticscholar(body, 2).unwrap();
        assert_eq!(items[0].doi.as_deref(), Some("10.2/xyz"));
        assert_eq!(items[0].published.as_deref(), Some("2024"));
    }

    #[test]
    fn crossref_strips_jats_and_reads_date() {
        let body = r#"{"message":{"items":[{"DOI":"10.3/Q","title":["Paper"],"abstract":"<jats:p>Hello <b>world</b></jats:p>","URL":"https://doi.org/10.3/Q","published":{"date-parts":[[2023,5]]},"author":[{"given":"A","family":"B"}]}]}}"#;
        let items = parse_crossref(body, 2).unwrap();
        assert_eq!(items[0].summary, "Hello world");
        assert_eq!(items[0].published.as_deref(), Some("2023-5"));
    }

    #[test]
    fn pubmed_abstract_xml_parses() {
        let xml = r#"<PubmedArticleSet><PubmedArticle><MedlineCitation><PMID>111</PMID></MedlineCitation><Article><Abstract><AbstractText Label="X">Hello <i>world</i>.</AbstractText></Abstract></Article></PubmedArticle></PubmedArticleSet>"#;
        let m = parse_pubmed_abstracts(xml);
        assert!(m.get("111").unwrap().contains("Hello world"));
    }

    #[test]
    fn pubmed_two_step_parse() {
        let s = r#"{"esearchresult":{"idlist":["111","222"]}}"#;
        let ids = parse_pubmed_ids(s).unwrap();
        assert_eq!(ids, vec!["111", "222"]);
        let sum = r#"{"result":{"uids":["111"],"111":{"title":"Free PubMed Paper","pubdate":"2024","authors":[{"name":"C"}],"articleids":[{"idtype":"doi","value":"10.4/PM"}],"fulljournalname":"Journal"}}}"#;
        let items = parse_pubmed_summary(sum, 2).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].url, "https://doi.org/10.4/pm");
    }
}
