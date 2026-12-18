//! Extractive instruction/chat JSONL rows for LittleBit distill and reflex.

use crate::models::Item;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// Result of appending items to the dataset.
#[derive(Debug, Clone, Default)]
pub struct AppendStats {
    pub rows_added: usize,
    pub rows_existing: usize,
    pub rows_skipped_existing: usize,
    pub file_rows_after: usize,
}

/// Build the extractive assistant response from title + abstract/snippet only.
pub fn extractive_response(item: &Item) -> String {
    let mut out = String::new();
    out.push_str(&format!("Title: {}\n", item.title.trim()));
    out.push_str(&format!("Source: {}\n", item.source));
    out.push_str(&format!("URL: {}\n", item.url.trim()));
    if let Some(d) = &item.doi {
        out.push_str(&format!("DOI: {d}\n"));
    }
    if let Some(p) = &item.published {
        out.push_str(&format!("Published: {p}\n"));
    }
    if let Some(e) = &item.extra {
        out.push_str(&format!("Metadata: {e}\n"));
    }
    if item.summary.trim().is_empty() {
        out.push_str("Abstract: not returned by the source (metadata only).\n");
    } else {
        out.push_str(&format!("Abstract: {}\n", item.summary.trim()));
    }
    out
}

/// One JSONL row: instruction/context/response plus LittleBit `messages` and `source`.
pub fn row_for(item: &Item, topic: &str, date: &str) -> Value {
    let instruction = format!(
        "Summarize this {} result for the research topic \"{}\". Use only the text given; do not add facts.",
        item.source, topic
    );
    let context =
        format!("Research topic: {topic}\nResult source: {}\nTitle: {}\nURL: {}", item.source, item.title, item.url);
    let response = extractive_response(item);
    let user = format!("{instruction}\n\n{context}");
    let system = "You are a research assistant. Reproduce only what the source text says. Never invent facts. If the abstract is missing, say it was not returned.";
    let mut row = json!({
        "id": item.id,
        "instruction": instruction,
        "context": context,
        "response": response,
        "source_url": item.url,
        "source": item.source,
        "topic": topic,
        "date": date,
        "provenance": "extractive",
        "dedupe_key": item.dedupe_key,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
            {"role": "assistant", "content": response},
        ],
    });
    if let Some(d) = &item.doi {
        row["doi"] = json!(d);
    }
    row
}

/// Read existing row ids from a JSONL file (missing file = empty).
pub fn existing_ids(path: &Path) -> HashSet<String> {
    let mut ids = HashSet::new();
    let Ok(text) = fs::read_to_string(path) else {
        return ids;
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                ids.insert(id.to_string());
            }
        }
    }
    ids
}

/// Count non-empty lines in a file.
pub fn count_rows(path: &Path) -> usize {
    fs::read_to_string(path).map(|t| t.lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(0)
}

/// Append rows for items not already in the dataset. Creates the file (empty) if absent.
pub fn append_rows(path: &Path, items: &[(&Item, &str)], date: &str) -> io::Result<AppendStats> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let existing = existing_ids(path);
    let mut open = OpenOptions::new().create(true).append(true).open(path)?;
    let mut stats = AppendStats { rows_existing: existing.len(), ..Default::default() };
    for (item, topic) in items {
        if existing.contains(&item.id) {
            stats.rows_skipped_existing += 1;
            continue;
        }
        let row = row_for(item, topic, date);
        let line = serde_json::to_string(&row).map_err(io::Error::other)?;
        writeln!(open, "{line}")?;
        stats.rows_added += 1;
    }
    stats.file_rows_after = count_rows(path);
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::make_item;

    #[test]
    fn row_has_instruction_context_response_and_messages() {
        let item = make_item(
            "arxiv",
            "Free Agents",
            "https://arxiv.org/abs/1",
            Some("10.1/x"),
            "An extractive abstract.",
            Some("2025-01-01"),
            None,
        );
        let row = row_for(&item, "agentic research", "2026-12-18");
        assert!(row["instruction"].as_str().unwrap().contains("agentic research"));
        assert!(row["context"].as_str().unwrap().contains("Research topic"));
        assert!(row["response"].as_str().unwrap().contains("An extractive abstract."));
        assert_eq!(row["source_url"], "https://arxiv.org/abs/1");
        assert_eq!(row["provenance"], "extractive");
        assert_eq!(row["messages"].as_array().unwrap().len(), 3);
        assert!(row["messages"][2]["content"].as_str().unwrap().contains("Title: Free Agents"));
    }

    #[test]
    fn missing_abstract_is_marked_honestly() {
        let item = make_item("github", "a/b", "https://github.com/a/b", None, "", None, None);
        let row = row_for(&item, "t", "2026-01-01");
        assert!(row["response"].as_str().unwrap().contains("not returned by the source"));
    }

    #[test]
    fn append_dedupes_existing_ids() {
        let dir = std::env::temp_dir().join(format!("rw-ds-{}", std::process::id()));
        let path = dir.join("researcher-test.jsonl");
        let _ = fs::remove_dir_all(&dir);
        let mut a = make_item("arxiv", "T", "https://x/1", None, "abs", None, None);
        crate::dedupe::stamp(&mut a);
        let first = append_rows(&path, &[(&a, "topic")], "2026-01-01").unwrap();
        assert_eq!(first.rows_added, 1);
        let second = append_rows(&path, &[(&a, "topic")], "2026-01-01").unwrap();
        assert_eq!(second.rows_added, 0);
        assert_eq!(second.rows_skipped_existing, 1);
        assert_eq!(second.file_rows_after, 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
