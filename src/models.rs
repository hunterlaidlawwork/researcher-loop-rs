//! Shared data types.

use serde::{Deserialize, Serialize};

/// One research item returned by a source adapter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Item {
    pub source: String,
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    /// Extractive summary from the source text, bounded to [`crate::config::MAX_SUMMARY_CHARS`].
    #[serde(default)]
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    /// Authors, stars, language, venue or other factual metadata from the response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<String>,
    /// Unique key used to dedupe (`doi:...` or `url:...`).
    #[serde(default)]
    pub dedupe_key: String,
    /// Short stable id (first 12 hex chars of sha256(dedupe_key)).
    #[serde(default)]
    pub id: String,
}

/// One source's aggregated outcome for a run.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceStat {
    pub source: String,
    pub ok: bool,
    pub requests: u32,
    pub fetched: usize,
    pub unique: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_paid: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Outcome of one adapter call for one topic.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceOutcome {
    pub source: String,
    pub ok: bool,
    pub count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_paid: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(default)]
    pub items: Vec<Item>,
}
