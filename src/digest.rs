//! Markdown digest and per-item notes.

use crate::models::{Item, SourceStat};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One topic plus its unique items.
#[derive(Debug, Clone)]
pub struct TopicDigest {
    pub topic: String,
    pub items: Vec<Item>,
}

/// Paths written by [`write_library`].
#[derive(Debug, Clone)]
pub struct DigestPaths {
    pub digest_path: PathBuf,
    pub items_dir: PathBuf,
    pub item_notes_written: usize,
}

fn escape_md(s: &str) -> String {
    s.replace('|', "\\|")
}

/// Per-item note markdown.
pub fn note_markdown(item: &Item, topic: &str, date: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", item.title.replace('\n', " ")));
    out.push_str(&format!("- Source: {}\n", item.source));
    out.push_str(&format!("- Topic: {topic}\n"));
    out.push_str(&format!("- URL: <{}>\n", item.url));
    if let Some(d) = &item.doi {
        out.push_str(&format!("- DOI: [{d}](https://doi.org/{d})\n"));
    }
    if let Some(p) = &item.published {
        out.push_str(&format!("- Published: {p}\n"));
    }
    if let Some(e) = &item.extra {
        out.push_str(&format!("- Metadata: {e}\n"));
    }
    out.push_str(&format!("- Retrieved: {date}\n"));
    out.push_str(&format!("- Provenance: extractive from the source response (`{}`); no facts added\n", item.source));
    out.push_str("\n## Extractive summary\n\n");
    if item.summary.trim().is_empty() {
        out.push_str("The source returned metadata only (no abstract or description).\n");
    } else {
        out.push_str(item.summary.trim());
        out.push('\n');
    }
    out.push_str("\n## Citation\n\n");
    out.push_str(&format!("{}. {}. {}.", item.title, item.source, item.url));
    if let Some(d) = &item.doi {
        out.push_str(&format!(" https://doi.org/{d}"));
    }
    out.push('\n');
    out
}

/// Write `library/<date>/digest.md` and `library/<date>/items/<source>-<id>.md`.
pub fn write_library(
    library_dir: &Path,
    date: &str,
    topics: &[TopicDigest],
    stats: &[SourceStat],
    skipped_paid: &[String],
    offline: bool,
) -> io::Result<DigestPaths> {
    let day_dir = library_dir.join(date);
    let items_dir = day_dir.join("items");
    fs::create_dir_all(&items_dir)?;

    let mut notes = 0usize;
    for t in topics {
        for item in &t.items {
            let name = format!("{}-{}.md", item.source, item.id);
            let path = items_dir.join(name);
            fs::write(&path, note_markdown(item, &t.topic, date))?;
            notes += 1;
        }
    }

    let mut digest = String::new();
    digest.push_str(&format!("# Research digest — {date}\n\n"));
    digest.push_str(
        "Free sources only. No paid API, no x402 payment. Summaries are extractive from the source response.\n\n",
    );
    digest.push_str(&format!(
        "- Mode: {}\n- Topics: {}\n- Unique items: {}\n\n",
        if offline { "offline fixtures" } else { "live network" },
        topics.len(),
        topics.iter().map(|t| t.items.len()).sum::<usize>()
    ));

    digest.push_str("## Per-source results\n\n");
    digest.push_str("| Source | OK | Requests | Fetched | Unique | Error / notes |\n|---|---|---:|---:|---:|---|\n");
    for s in stats {
        let mut note = String::new();
        if !s.errors.is_empty() {
            note.push_str(&s.errors.join("; "));
        }
        if !s.notes.is_empty() {
            if !note.is_empty() {
                note.push_str("; ");
            }
            note.push_str(&s.notes.join("; "));
        }
        digest.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            s.source,
            if s.ok { "yes" } else { "no" },
            s.requests,
            s.fetched,
            s.unique,
            escape_md(&note)
        ));
    }
    digest.push('\n');

    for t in topics {
        digest.push_str(&format!("## Topic: {}\n\n", t.topic));
        if t.items.is_empty() {
            digest.push_str("No unique items returned for this topic.\n\n");
            continue;
        }
        for (i, item) in t.items.iter().enumerate() {
            digest.push_str(&format!("### {}. {}\n\n", i + 1, item.title.replace('\n', " ")));
            digest.push_str(&format!("- Source: {} | URL: <{}>", item.source, item.url));
            if let Some(d) = &item.doi {
                digest.push_str(&format!(" | DOI: [{d}](https://doi.org/{d})"));
            }
            if let Some(p) = &item.published {
                digest.push_str(&format!(" | Published: {p}"));
            }
            digest.push('\n');
            if let Some(e) = &item.extra {
                digest.push_str(&format!("- Metadata: {e}\n"));
            }
            if item.summary.trim().is_empty() {
                digest.push_str("- Summary: metadata only (no abstract/description returned)\n");
            } else {
                digest.push_str(&format!("- Summary: {}\n", item.summary.trim()));
            }
            digest.push_str(&format!("- Note: `items/{}-{}.md`\n\n", item.source, item.id));
        }
    }

    digest.push_str("## Free-research methods observed\n\n");
    digest.push_str("- Free keyless sources queried: BluePages public catalog/invoke, arXiv Atom, OpenAlex, Semantic Scholar Graph, Crossref, PubMed E-utilities, Hugging Face API, GitHub search, Wikipedia MediaWiki API.\n");
    if skipped_paid.is_empty() {
        digest.push_str("- BluePages: no paid/x402 refusal in this run.\n");
    } else {
        digest.push_str(&format!(
            "- BluePages paid/listing-token refusals skipped without payment ({}):\n",
            skipped_paid.len()
        ));
        for s in skipped_paid {
            digest.push_str(&format!("  - {s}\n"));
        }
    }
    digest.push_str("- Planning uses free LLM seats only (keyless OVHcloud, OpenRouter free when a key exists, or `free-council`), with deterministic fallback.\n");

    let digest_path = day_dir.join("digest.md");
    fs::write(&digest_path, digest)?;
    Ok(DigestPaths { digest_path, items_dir, item_notes_written: notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::make_item;

    #[test]
    fn note_is_cited_and_extractive() {
        let item = make_item(
            "arxiv",
            "A Paper",
            "https://arxiv.org/abs/1",
            Some("10.1/x"),
            "Only this sentence.",
            Some("2025-01-01"),
            None,
        );
        let md = note_markdown(&item, "topic", "2026-12-18");
        assert!(md.contains("<https://arxiv.org/abs/1>"));
        assert!(md.contains("Only this sentence."));
        assert!(md.contains("no facts added"));
    }
}
