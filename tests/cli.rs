//! End-to-end CLI tests using only local fixtures (no live network).

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_research-worker")
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn temp_dir(tag: &str) -> PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("rw-cli-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_json(args: &[&str]) -> (bool, Value) {
    let out = Command::new(bin()).args(args).output().expect("run research-worker");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let v: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| {
        panic!("stdout was not JSON ({e}). stdout={stdout} stderr={stderr}");
    });
    (out.status.success(), v)
}

#[test]
fn run_offline_fixtures_end_to_end() {
    let tmp = temp_dir("run");
    let data = tmp.join("data");
    let fx = fixtures();
    let args = [
        "--data-dir".to_string(),
        data.to_string_lossy().to_string(),
        "--hermes-home".to_string(),
        tmp.join("hermes").to_string_lossy().to_string(),
        "run".into(),
        "--topic".into(),
        "free agentic research methods".into(),
        "--per-source".into(),
        "3".into(),
        "--offline-fixtures".into(),
        fx.to_string_lossy().to_string(),
        "--date".into(),
        "2026-12-18".into(),
        "--json".into(),
    ];
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let (ok, v) = run_json(&arg_refs);
    assert!(ok, "run should succeed: {v}");
    assert_eq!(v["ok"], true);
    assert_eq!(v["date"], "2026-12-18");
    assert_eq!(v["offline"], true);
    assert_eq!(v["totals"]["items_fetched"], 18);
    assert_eq!(v["totals"]["unique_items"], 14);
    assert_eq!(v["totals"]["notes_written"], 14);
    assert_eq!(v["totals"]["dataset_rows_added"], 14);
    assert_eq!(v["totals"]["dataset_total_rows"], 14);
    assert_eq!(v["source_stats"].as_array().unwrap().len(), 9);

    // BluePages paid/listing refusals are skipped with a note, never paid.
    let bp = v["source_stats"].as_array().unwrap().iter().find(|s| s["source"] == "bluepages").unwrap();
    assert_eq!(bp["unique"], 2);
    assert_eq!(bp["skipped_paid"].as_array().unwrap().len(), 1);
    let skipped = v["skipped_paid"].to_string();
    assert!(skipped.contains("wikipedia-summary"));
    assert!(skipped.contains("skipped"));

    // Digest, note and dataset files exist with expected shapes.
    let digest = PathBuf::from(v["totals"]["digest_path"].as_str().unwrap());
    assert!(digest.is_file());
    let dtext = std::fs::read_to_string(&digest).unwrap();
    assert!(dtext.contains("Free Agentic Research Loops"));
    assert!(dtext.contains("wikipedia-summary"));
    assert!(dtext.contains("Per-source results"));
    assert!(dtext.contains("Free-research methods observed"));

    let dataset = PathBuf::from(v["totals"]["dataset_path"].as_str().unwrap());
    let rows: Vec<Value> =
        std::fs::read_to_string(&dataset).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(rows.len(), 14);
    let row = &rows[0];
    assert!(row.get("instruction").is_some());
    assert!(row.get("context").is_some());
    assert!(row.get("response").is_some());
    assert!(row.get("source_url").unwrap().as_str().unwrap().starts_with("http"));
    assert_eq!(row["provenance"], "extractive");
    assert_eq!(row["messages"].as_array().unwrap().len(), 3);
    // Dedupe by DOI: the shared paper across arxiv/openalex/crossref/pubmed appears once.
    assert_eq!(rows.iter().filter(|r| r["doi"] == "10.5555/agentic.001").count(), 1);
    assert_eq!(rows.iter().filter(|r| r["doi"] == "10.5555/agentic.002").count(), 1);

    // Second run the same day adds no duplicate dataset rows.
    let (ok2, v2) = run_json(&arg_refs);
    assert!(ok2);
    assert_eq!(v2["totals"]["dataset_rows_added"], 0);
    assert_eq!(v2["totals"]["dataset_rows_skipped_existing"], 14);
    assert_eq!(v2["totals"]["dataset_total_rows"], 14);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn run_rotates_default_topic_when_no_topic_flag() {
    let tmp = temp_dir("rotate");
    let data = tmp.join("data");
    let args = [
        "--data-dir".to_string(),
        data.to_string_lossy().to_string(),
        "--hermes-home".to_string(),
        tmp.join("hermes").to_string_lossy().to_string(),
        "run".into(),
        "--offline-fixtures".into(),
        fixtures().to_string_lossy().to_string(),
        "--date".into(),
        "2026-12-18".into(),
        "--per-source".into(),
        "1".into(),
        "--json".into(),
    ];
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let (ok, v) = run_json(&arg_refs);
    assert!(ok);
    let expected = research_worker::config::topic_for_day("2026-12-18");
    assert_eq!(v["topics"][0], expected);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn plan_offline_uses_fixture_seat_and_falls_back_when_missing() {
    let tmp = temp_dir("plan");
    let data = tmp.join("data");
    let args = [
        "--data-dir".to_string(),
        data.to_string_lossy().to_string(),
        "--hermes-home".to_string(),
        tmp.join("hermes").to_string_lossy().to_string(),
        "plan".into(),
        "--topic".into(),
        "free agentic research methods".into(),
        "--offline-fixtures".into(),
        fixtures().to_string_lossy().to_string(),
        "--date".into(),
        "2026-12-18".into(),
        "--json".into(),
    ];
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let (ok, v) = run_json(&arg_refs);
    assert!(ok);
    assert_eq!(v["provider"], "ovhcloud");
    assert!(v["queries"].as_array().unwrap().len() >= 3);
    assert!(v["follow_up_questions"].as_array().unwrap().len() >= 2);
    assert!(data.join("plan.json").is_file());
    assert!(data.join("plans/plan-2026-12-18.json").is_file());

    // Missing fixtures -> deterministic fallback, still no network.
    let empty = tmp.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let args2 = [
        "--data-dir".to_string(),
        tmp.join("data2").to_string_lossy().to_string(),
        "--hermes-home".to_string(),
        tmp.join("hermes").to_string_lossy().to_string(),
        "plan".into(),
        "--topic".into(),
        "free agentic research methods".into(),
        "--offline-fixtures".into(),
        empty.to_string_lossy().to_string(),
        "--date".into(),
        "2026-12-18".into(),
        "--json".into(),
    ];
    let refs2: Vec<&str> = args2.iter().map(|s| s.as_str()).collect();
    let (ok2, v2) = run_json(&refs2);
    assert!(ok2);
    assert_eq!(v2["provider"], "deterministic");
    assert!(v2["fallback_reason"].as_str().is_some());
    assert!(v2["queries"].as_array().unwrap().len() >= 3);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn teach_without_dataset_fails_honestly() {
    let tmp = temp_dir("teach");
    let args = [
        "--data-dir".to_string(),
        tmp.join("data").to_string_lossy().to_string(),
        "--hermes-home".to_string(),
        tmp.join("hermes").to_string_lossy().to_string(),
        "teach".into(),
        "--date".into(),
        "2026-12-18".into(),
        "--littlebit-root".into(),
        tmp.join("lb").to_string_lossy().to_string(),
        "--json".into(),
    ];
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let (ok, v) = run_json(&refs);
    assert!(!ok);
    assert_eq!(v["ok"], false);
    assert!(v["error"].as_str().unwrap().contains("dataset not found"));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn cron_dry_run_prints_plan_without_writing() {
    let tmp = temp_dir("cron");
    let profile_home = tmp.join("profiles");
    let config_home = tmp.join("config");
    let args = [
        "--data-dir".to_string(),
        tmp.join("data").to_string_lossy().to_string(),
        "--hermes-home".to_string(),
        tmp.join("hermes").to_string_lossy().to_string(),
        "cron".into(),
        "install".into(),
        "--at".into(),
        "07:30".into(),
        "--profile".into(),
        "researcher".into(),
        "--profile-home".into(),
        profile_home.to_string_lossy().to_string(),
        "--config-home".into(),
        config_home.to_string_lossy().to_string(),
        "--binary".into(),
        "/opt/fake/research-worker".into(),
        "--deliver".into(),
        "local".into(),
        "--dry-run".into(),
        "--json".into(),
    ];
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let (ok, v) = run_json(&refs);
    assert!(ok);
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["hermes_cron"]["schedule"], "30 7 * * *");
    assert!(v["systemd"]["timer_content"].as_str().unwrap().contains("OnCalendar=*-*-* 07:45:00"));
    assert!(v["script_content"].as_str().unwrap().contains("run || exit 1"));
    assert!(!Path::new(v["script_path"].as_str().unwrap()).exists());
    assert!(!Path::new(v["systemd"]["service_path"].as_str().unwrap()).exists());
    let _ = std::fs::remove_dir_all(&tmp);
}
