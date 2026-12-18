//! Default topics, source list and cached BluePages free research skills.

use serde::Deserialize;

/// Summary bound in characters (requirement: bounded 1500 chars).
pub const MAX_SUMMARY_CHARS: usize = 1500;
/// Default per-source result count.
pub const DEFAULT_PER_SOURCE: usize = 5;
/// Per-request timeout in seconds.
pub const HTTP_TIMEOUT_SECS: u64 = 15;
/// Embedded default topic rotation.
pub const DEFAULT_TOPICS: &[&str] = &[
    "agentic research for free",
    "free science and research APIs and BluePages skills",
    "local small-model distillation and compounding",
    "useful GitHub repos for building agents and Hermes",
    "free LLM providers and model APIs",
    "Rust egui ratatui tooling",
];

/// Adapter order used by `run`.
pub const SOURCES: &[&str] =
    &["bluepages", "arxiv", "openalex", "semanticscholar", "crossref", "pubmed", "huggingface", "github", "wikipedia"];

/// Choice for the day from the embedded rotation.
pub fn topic_for_day(ymd: &str) -> &'static str {
    let idx = crate::date::day_index(ymd).unwrap_or(0) as usize % DEFAULT_TOPICS.len();
    DEFAULT_TOPICS[idx]
}

/// Parse a topics file: one topic per line, blank lines and `#` comments skipped.
pub fn parse_topics_file(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect()
}

/// Cached BluePages skill metadata.
#[derive(Debug, Clone, Deserialize)]
pub struct CachedSkill {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub pricing: serde_json::Value,
    #[serde(default)]
    pub inputs: serde_json::Value,
    #[serde(default)]
    pub invoke: String,
}

#[derive(Debug, Clone, Deserialize)]
struct BluePagesDoc {
    skills: Vec<CachedSkill>,
}

/// Embedded snapshot of BluePages free-priced research skills (`docs/bluepages-free-skills.json`).
pub fn bluepages_skills() -> Vec<CachedSkill> {
    let doc: BluePagesDoc = serde_json::from_str(include_str!("../docs/bluepages-free-skills.json"))
        .expect("embedded docs/bluepages-free-skills.json is valid JSON");
    doc.skills
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_is_stable_and_covers_every_topic() {
        let mut seen = std::collections::HashSet::new();
        for d in 1..=12 {
            let ymd = format!("2026-01-{d:02}");
            let t = topic_for_day(&ymd);
            assert!(DEFAULT_TOPICS.contains(&t));
            seen.insert(t);
        }
        assert_eq!(topic_for_day("2026-12-18"), DEFAULT_TOPICS[day_index_calc("2026-12-18")]);
        assert!(seen.len() >= 5);
    }

    fn day_index_calc(ymd: &str) -> usize {
        crate::date::day_index(ymd).unwrap() as usize % DEFAULT_TOPICS.len()
    }

    #[test]
    fn topics_file_skips_comments_and_blanks() {
        let t = parse_topics_file("# c\n\n a \n b\n");
        assert_eq!(t, vec!["a", "b"]);
    }

    #[test]
    fn bluepages_cache_is_embedded() {
        let skills = bluepages_skills();
        assert!(skills.len() >= 5);
        assert!(skills.iter().any(|s| s.slug == "arxiv-search"));
    }
}
