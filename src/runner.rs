//! `research-worker run`: query every free adapter for each topic, dedupe, write the digest,
//! notes and dataset rows.

use crate::adapters;
use crate::config::SOURCES;
use crate::dataset;
use crate::dedupe::Dedupe;
use crate::digest::{self, TopicDigest};
use crate::http::Client;
use crate::models::{Item, SourceStat};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Options for one run.
#[derive(Debug, Clone)]
pub struct RunOptions {
    pub data_dir: PathBuf,
    pub date: String,
    pub topics: Vec<String>,
    pub per_source: usize,
    pub offline: Option<PathBuf>,
}

/// Totals printed at the end of a run.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RunTotals {
    pub items_fetched: usize,
    pub unique_items: usize,
    pub notes_written: usize,
    pub dataset_rows_added: usize,
    pub dataset_rows_skipped_existing: usize,
    pub dataset_total_rows: usize,
    pub digest_path: String,
    pub dataset_path: String,
    pub items_dir: String,
}

/// Full machine-readable run report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub ok: bool,
    pub date: String,
    pub topics: Vec<String>,
    pub per_source: usize,
    pub offline: bool,
    pub data_dir: String,
    pub source_stats: Vec<SourceStat>,
    pub totals: RunTotals,
    pub skipped_paid: Vec<String>,
    pub error: Option<String>,
}

/// Execute a run.
pub fn run(opts: &RunOptions) -> RunReport {
    let client = Client::new(crate::config::HTTP_TIMEOUT_SECS, opts.offline.clone());
    let library_dir = opts.data_dir.join("library");
    let dataset_path = opts.data_dir.join("datasets").join(format!("researcher-{}.jsonl", opts.date));

    let mut stats: Vec<SourceStat> =
        SOURCES.iter().map(|s| SourceStat { source: (*s).to_string(), ok: true, ..Default::default() }).collect();
    let index: HashMap<&str, usize> = SOURCES.iter().enumerate().map(|(i, s)| (*s, i)).collect();

    // Items are deduped within the run; dataset rows are additionally deduped by id against
    // the existing file so a second run the same day never appends duplicates.
    let mut dedupe = Dedupe::new();

    let mut topic_digests: Vec<TopicDigest> = Vec::new();
    let mut picked: Vec<(Item, String)> = Vec::new();
    let mut skipped_paid: Vec<String> = Vec::new();

    for topic in &opts.topics {
        let mut t_items: Vec<Item> = Vec::new();
        for source in SOURCES {
            let st = &mut stats[index[source]];
            st.requests += 1;
            let outcome = adapters::search(source, topic, opts.per_source, &client);
            st.fetched += outcome.count;
            if !outcome.ok {
                st.ok = false;
            }
            if let Some(e) = &outcome.error {
                if !st.errors.iter().any(|x| x == e) {
                    st.errors.push(e.clone());
                }
            }
            for n in &outcome.notes {
                st.notes.push(format!("[{topic}] {n}"));
            }
            for p in &outcome.skipped_paid {
                if !st.skipped_paid.contains(p) {
                    st.skipped_paid.push(p.clone());
                }
                if !skipped_paid.contains(p) {
                    skipped_paid.push(p.clone());
                }
            }
            for item in outcome.items {
                if dedupe.admit(&item.dedupe_key) {
                    st.unique += 1;
                    picked.push((item.clone(), topic.clone()));
                    t_items.push(item);
                }
            }
        }
        topic_digests.push(TopicDigest { topic: topic.clone(), items: t_items });
    }

    let digest_res =
        digest::write_library(&library_dir, &opts.date, &topic_digests, &stats, &skipped_paid, client.is_offline());
    let (digest_path, items_dir, notes_written) = match digest_res {
        Ok(p) => (p.digest_path, p.items_dir, p.item_notes_written),
        Err(e) => {
            return RunReport {
                ok: false,
                date: opts.date.clone(),
                topics: opts.topics.clone(),
                per_source: opts.per_source,
                offline: client.is_offline(),
                data_dir: opts.data_dir.to_string_lossy().to_string(),
                source_stats: stats,
                totals: RunTotals::default(),
                skipped_paid,
                error: Some(format!("writing library: {e}")),
            };
        }
    };

    let refs: Vec<(&Item, &str)> = picked.iter().map(|(i, t)| (i, t.as_str())).collect();
    let append = match dataset::append_rows(&dataset_path, &refs, &opts.date) {
        Ok(a) => a,
        Err(e) => {
            let items_fetched: usize = stats.iter().map(|s| s.fetched).sum();
            let totals_err = RunTotals {
                items_fetched,
                unique_items: picked.len(),
                notes_written,
                digest_path: digest_path.to_string_lossy().to_string(),
                items_dir: items_dir.to_string_lossy().to_string(),
                ..Default::default()
            };
            return RunReport {
                ok: false,
                date: opts.date.clone(),
                topics: opts.topics.clone(),
                per_source: opts.per_source,
                offline: client.is_offline(),
                data_dir: opts.data_dir.to_string_lossy().to_string(),
                source_stats: stats,
                totals: totals_err,
                skipped_paid,
                error: Some(format!("writing dataset: {e}")),
            };
        }
    };

    let items_fetched: usize = stats.iter().map(|s| s.fetched).sum();
    let unique_items = picked.len();
    let totals = RunTotals {
        items_fetched,
        unique_items,
        notes_written,
        dataset_rows_added: append.rows_added,
        dataset_rows_skipped_existing: append.rows_skipped_existing,
        dataset_total_rows: append.file_rows_after,
        digest_path: digest_path.to_string_lossy().to_string(),
        dataset_path: dataset_path.to_string_lossy().to_string(),
        items_dir: items_dir.to_string_lossy().to_string(),
    };
    // A run is "ok" when at least one source returned items and no fatal write error occurred.
    let ok = unique_items > 0 && stats.iter().any(|s| s.fetched > 0);
    let error = if unique_items == 0 { Some("no items fetched from any source".to_string()) } else { None };
    RunReport {
        ok,
        date: opts.date.clone(),
        topics: opts.topics.clone(),
        per_source: opts.per_source,
        offline: client.is_offline(),
        data_dir: opts.data_dir.to_string_lossy().to_string(),
        source_stats: stats,
        totals,
        skipped_paid,
        error,
    }
}

/// Human-readable report.
pub fn render_report(r: &RunReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "research-worker run — {} — {} topic(s), per-source {}, {}\n",
        r.date,
        r.topics.len(),
        r.per_source,
        if r.offline { "offline fixtures" } else { "live network" }
    ));
    for t in &r.topics {
        out.push_str(&format!("  topic: {t}\n"));
    }
    out.push_str(&format!(
        "{:<16} {:<5} {:>4} {:>8} {:>7}  {}\n",
        "SOURCE", "OK", "REQ", "FETCHED", "UNIQUE", "ERROR / NOTE"
    ));
    for s in &r.source_stats {
        let mut note = Vec::new();
        if !s.errors.is_empty() {
            note.push(s.errors.join("; "));
        }
        if !s.skipped_paid.is_empty() {
            note.push(format!("{} paid/x402 skill(s) skipped", s.skipped_paid.len()));
        }
        for n in &s.notes {
            note.push(n.clone());
        }
        let note_s = crate::http::snippet(&note.join("; "), 150);
        out.push_str(&format!(
            "{:<16} {:<5} {:>4} {:>8} {:>7}  {}\n",
            s.source,
            if s.ok { "yes" } else { "no" },
            s.requests,
            s.fetched,
            s.unique,
            note_s
        ));
    }
    out.push_str(&format!(
        "\nitems fetched: {}\nunique: {}\nnotes written: {}\ndataset rows added: {} (existing skipped: {}, total rows: {})\n",
        r.totals.items_fetched,
        r.totals.unique_items,
        r.totals.notes_written,
        r.totals.dataset_rows_added,
        r.totals.dataset_rows_skipped_existing,
        r.totals.dataset_total_rows
    ));
    out.push_str(&format!("digest: {}\n", r.totals.digest_path));
    out.push_str(&format!("dataset: {}\n", r.totals.dataset_path));
    if !r.skipped_paid.is_empty() {
        out.push_str("BluePages free-priced skills skipped without payment:\n");
        for s in &r.skipped_paid {
            out.push_str(&format!("  - {s}\n"));
        }
    }
    if let Some(e) = &r.error {
        out.push_str(&format!("error: {e}\n"));
    }
    out
}
