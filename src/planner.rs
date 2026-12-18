//! Free agentic query planner.
//!
//! Tries free LLM seats in order: keyless OVHcloud AI Endpoints, OpenRouter free model when
//! `OPENROUTER_API_KEY` exists, then the `free-council` binary. Any failure falls back to a
//! deterministic query set. Never uses a paid API and never prints a key.

use crate::http::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const OVH_BASE: &str = "https://oai.endpoints.kepler.ai.cloud.ovh.net/v1";
const OVH_MODELS: &[&str] = &["DeepSeek-V4.1-Flash-1017", "gpt-oss-120b"];
const OPENROUTER_BASE: &str = "https://openrouter.ai/api/v1";
const OPENROUTER_MODELS: &[&str] = &["google/gemma-4-26b-a4b-it:free", "google/gemma-4-31b-it:free"];
const PLAN_MAX_TOKENS: u32 = 400;

/// One provider attempt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attempt {
    pub provider: String,
    pub model: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Saved plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub topic: String,
    pub date: String,
    pub provider: String,
    pub model: String,
    pub queries: Vec<String>,
    pub follow_up_questions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<String>,
    pub attempts: Vec<Attempt>,
}

/// Options for `plan`.
#[derive(Debug, Clone)]
pub struct PlanOptions {
    pub data_dir: PathBuf,
    pub date: String,
    pub topic: String,
    pub offline: Option<PathBuf>,
    pub hermes_home: PathBuf,
    pub profile: String,
}

/// Deterministic fallback queries for a topic.
pub fn deterministic_queries(topic: &str) -> Vec<String> {
    vec![
        topic.to_string(),
        format!("{topic} arxiv paper"),
        format!("{topic} survey review"),
        format!("{topic} github repository"),
        format!("{topic} free api without key"),
    ]
}

/// Deterministic fallback follow-up questions.
pub fn deterministic_followups(topic: &str) -> Vec<String> {
    vec![
        format!("Which free, keyless sources cover \"{topic}\" best?"),
        format!("What recent papers evaluate \"{topic}\"?"),
        format!("Which open-source repositories implement \"{topic}\"?"),
    ]
}

/// The planner prompt.
pub fn prompt_for(topic: &str) -> String {
    format!(
        "You plan free research for the topic: \"{topic}\".\n\
Return JSON only, no markdown:\n\
{{\"queries\":[\"...\"],\"follow_up_questions\":[\"...\"]}}\n\
Rules: 3-5 short, specific search queries with scientific and engineering angles; 2-4 follow-up questions. Do not mention paid APIs."
    )
}

/// Extract the answer text from an OpenAI-compatible chat completion body.
pub fn extract_chat_answer(body: &str) -> Result<String, String> {
    let root: Value = serde_json::from_str(body).map_err(|_| "response was not JSON".to_string())?;
    if let Some(msg) = root.get("error").and_then(|e| e.get("message").or(Some(e))).and_then(|m| m.as_str()) {
        return Err(format!("provider error: {}", crate::http::snippet(msg, 200)));
    }
    let msg = root
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .ok_or_else(|| "response has no choices[0].message".to_string())?;
    match msg.get("content") {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.clone()),
        Some(Value::Array(parts)) => {
            let joined: String =
                parts.iter().filter_map(|p| p.get("text").and_then(|t| t.as_str())).collect::<Vec<_>>().join("");
            if joined.trim().is_empty() {
                Err("empty message content".to_string())
            } else {
                Ok(joined)
            }
        }
        _ => Err("empty message content".to_string()),
    }
}

/// Pull the first JSON object out of model text (strips code fences / prose).
pub fn extract_json_object(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str(&text[start..=end]).ok()
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        for x in arr {
            if let Some(s) = x.as_str() {
                let t = s.trim();
                if !t.is_empty() && !out.iter().any(|o| o == t) {
                    out.push(t.to_string());
                }
            }
        }
    }
    out
}

/// Parse a planner answer into (queries, follow-ups). None when no usable JSON/query found.
pub fn parse_plan_answer(text: &str) -> Option<(Vec<String>, Vec<String>)> {
    let v = extract_json_object(text)?;
    let mut queries = string_list(v.get("queries").or_else(|| v.get("search_queries")));
    let mut followups =
        string_list(v.get("follow_up_questions").or_else(|| v.get("followups")).or_else(|| v.get("follow_up")));
    if queries.is_empty() {
        return None;
    }
    queries.truncate(5);
    followups.truncate(4);
    Some((queries, followups))
}

/// Ensure the plan has 3-5 queries and 2-4 follow-ups, padding deterministically if short.
pub fn normalize_plan(topic: &str, queries: Vec<String>, followups: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut qs = queries;
    for extra in deterministic_queries(topic) {
        if qs.len() >= 3 {
            break;
        }
        if !qs.contains(&extra) {
            qs.push(extra);
        }
    }
    qs.truncate(5);
    let mut fs = followups;
    for extra in deterministic_followups(topic) {
        if fs.len() >= 2 {
            break;
        }
        if !fs.contains(&extra) {
            fs.push(extra);
        }
    }
    fs.truncate(4);
    (qs, fs)
}

fn record_error(attempts: &mut Vec<Attempt>, provider: &str, model: &str, err: String) {
    attempts.push(Attempt {
        provider: provider.to_string(),
        model: model.to_string(),
        ok: false,
        status: None,
        error: Some(crate::http::snippet(&err, 200)),
    });
}

/// One chat-completion seat description.
struct ChatSeat<'a> {
    provider: &'a str,
    base: &'a str,
    models: &'a [&'a str],
    headers: &'a [(&'a str, &'a str)],
    fixtures: &'a [&'a str],
}

/// Ask a chat-completion endpoint (or an offline fixture) for a plan.
fn try_chat(
    seat: &ChatSeat<'_>,
    topic: &str,
    client: &Client,
    attempts: &mut Vec<Attempt>,
) -> Option<(Vec<String>, Vec<String>)> {
    let provider = seat.provider;
    let prompt = prompt_for(topic);
    if client.is_offline() {
        for name in seat.fixtures {
            if let Some(body) = client.fixture(name) {
                match extract_chat_answer(&body).ok().and_then(|a| parse_plan_answer(&a)) {
                    Some((q, f)) => {
                        attempts.push(Attempt {
                            provider: provider.to_string(),
                            model: seat.models.first().unwrap_or(&"fixture").to_string(),
                            ok: true,
                            status: Some(200),
                            error: None,
                        });
                        return Some((q, f));
                    }
                    None => {
                        record_error(attempts, provider, "fixture", format!("fixture {name} had no usable plan JSON"))
                    }
                }
            }
        }
        record_error(
            attempts,
            provider,
            seat.models.first().unwrap_or(&""),
            format!("offline: no fixture ({})", seat.fixtures.join(", ")),
        );
        return None;
    }
    let url = format!("{}/chat/completions", seat.base.trim_end_matches('/'));
    for model in seat.models {
        let body = json!({
            "model": model,
            "messages": [{"role": "user", "content": prompt}],
            "max_tokens": PLAN_MAX_TOKENS,
            "temperature": 0.2
        });
        match client.post_json(&url, &body, seat.headers) {
            Ok(resp) => {
                if resp.status >= 400 {
                    record_error(
                        attempts,
                        provider,
                        model,
                        format!("HTTP {}: {}", resp.status, crate::http::snippet(&resp.body, 160)),
                    );
                    if let Some(last) = attempts.last_mut() {
                        last.status = Some(resp.status);
                    }
                    continue;
                }
                match extract_chat_answer(&resp.body) {
                    Ok(answer) => match parse_plan_answer(&answer) {
                        Some((q, f)) => {
                            attempts.push(Attempt {
                                provider: provider.to_string(),
                                model: (*model).to_string(),
                                ok: true,
                                status: Some(resp.status),
                                error: None,
                            });
                            return Some((q, f));
                        }
                        None => record_error(attempts, provider, model, "answer had no usable JSON plan".to_string()),
                    },
                    Err(e) => record_error(attempts, provider, model, e),
                }
            }
            Err(e) => record_error(attempts, provider, model, e),
        }
    }
    None
}

/// Try the `free-council` CLI as the last free seat.
fn try_free_council(topic: &str, attempts: &mut Vec<Attempt>) -> Option<(Vec<String>, Vec<String>)> {
    let bin = std::env::var("RESEARCH_WORKER_FREE_COUNCIL").unwrap_or_else(|_| "free-council".to_string());
    let out = Command::new(&bin).args(["council", &prompt_for(topic), "--timeout", "30", "--max-seats", "2"]).output();
    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            match parse_plan_answer(&text) {
                Some((q, f)) => {
                    attempts.push(Attempt {
                        provider: "free-council".into(),
                        model: "council".into(),
                        ok: true,
                        status: None,
                        error: None,
                    });
                    Some((q, f))
                }
                None => {
                    record_error(attempts, "free-council", "council", "council output had no usable JSON plan".into());
                    None
                }
            }
        }
        Ok(o) => {
            record_error(
                attempts,
                "free-council",
                "council",
                format!(
                    "exit {}: {}",
                    o.status.code().unwrap_or(-1),
                    crate::http::snippet(&String::from_utf8_lossy(&o.stderr), 160)
                ),
            );
            None
        }
        Err(e) => {
            record_error(attempts, "free-council", "council", format!("cannot run {bin}: {e}"));
            None
        }
    }
}

/// Build a plan for `topic`, trying free seats then falling back deterministically.
pub fn plan(opts: &PlanOptions) -> Plan {
    let client = Client::new(45, opts.offline.clone());
    let mut attempts: Vec<Attempt> = Vec::new();
    let mut chosen: Option<(String, String, Vec<String>, Vec<String>)> = None;

    // 1. Keyless OVHcloud.
    if chosen.is_none() {
        let seat = ChatSeat {
            provider: "ovhcloud",
            base: OVH_BASE,
            models: OVH_MODELS,
            headers: &[],
            fixtures: &["planner_ovh.json", "planner.json"],
        };
        if let Some((q, f)) = try_chat(&seat, &opts.topic, &client, &mut attempts) {
            let model = attempts
                .iter()
                .rev()
                .find(|a| a.ok && a.provider == "ovhcloud")
                .map(|a| a.model.clone())
                .unwrap_or_else(|| OVH_MODELS[0].to_string());
            chosen = Some(("ovhcloud".into(), model, q, f));
        }
    }

    // 2. OpenRouter free model when a key exists.
    if chosen.is_none() && !client.is_offline() {
        if let Some(key) = crate::envfile::resolve_key("OPENROUTER_API_KEY", &opts.hermes_home, &opts.profile) {
            let auth = format!("Bearer {key}");
            let headers = [("Authorization", auth.as_str())];
            let seat = ChatSeat {
                provider: "openrouter",
                base: OPENROUTER_BASE,
                models: OPENROUTER_MODELS,
                headers: &headers,
                fixtures: &[],
            };
            if let Some((q, f)) = try_chat(&seat, &opts.topic, &client, &mut attempts) {
                let model = attempts
                    .iter()
                    .rev()
                    .find(|a| a.ok && a.provider == "openrouter")
                    .map(|a| a.model.clone())
                    .unwrap_or_else(|| OPENROUTER_MODELS[0].to_string());
                chosen = Some(("openrouter".into(), model, q, f));
            }
        } else {
            attempts.push(Attempt {
                provider: "openrouter".into(),
                model: OPENROUTER_MODELS[0].into(),
                ok: false,
                status: None,
                error: Some("no OPENROUTER_API_KEY in env or Hermes .env".into()),
            });
        }
    }

    // 3. free-council CLI.
    if chosen.is_none() && !client.is_offline() {
        if let Some((q, f)) = try_free_council(&opts.topic, &mut attempts) {
            chosen = Some(("free-council".into(), "council".into(), q, f));
        }
    }

    match chosen {
        Some((provider, model, q, f)) => {
            let (queries, followups) = normalize_plan(&opts.topic, q, f);
            Plan {
                topic: opts.topic.clone(),
                date: opts.date.clone(),
                provider,
                model,
                queries,
                follow_up_questions: followups,
                fallback_reason: None,
                attempts,
            }
        }
        None => {
            let reason = attempts
                .iter()
                .rev()
                .find_map(|a| a.error.clone())
                .unwrap_or_else(|| "no free LLM seat answered".to_string());
            Plan {
                topic: opts.topic.clone(),
                date: opts.date.clone(),
                provider: "deterministic".into(),
                model: "none".into(),
                queries: deterministic_queries(&opts.topic),
                follow_up_questions: deterministic_followups(&opts.topic),
                fallback_reason: Some(reason),
                attempts,
            }
        }
    }
}

/// Save the plan to `<data>/plans/plan-<date>.json` and `<data>/plan.json`.
pub fn save_plan(plan: &Plan, data_dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let plans_dir = data_dir.join("plans");
    std::fs::create_dir_all(&plans_dir).map_err(|e| format!("creating {}: {e}", plans_dir.display()))?;
    let dated = plans_dir.join(format!("plan-{}.json", plan.date));
    let latest = data_dir.join("plan.json");
    let body = serde_json::to_string_pretty(plan).map_err(|e| e.to_string())?;
    std::fs::write(&dated, format!("{body}\n")).map_err(|e| format!("writing {}: {e}", dated.display()))?;
    std::fs::write(&latest, format!("{body}\n")).map_err(|e| format!("writing {}: {e}", latest.display()))?;
    Ok((dated, latest))
}

/// Human summary of a plan.
pub fn render_plan(p: &Plan) -> String {
    let mut out = String::new();
    out.push_str(&format!("research-worker plan — {} — {}\n", p.date, p.topic));
    out.push_str(&format!("provider: {} ({})", p.provider, p.model));
    if let Some(r) = &p.fallback_reason {
        out.push_str(&format!(" | fallback: {r}"));
    }
    out.push('\n');
    out.push_str("queries:\n");
    for q in &p.queries {
        out.push_str(&format!("  - {q}\n"));
    }
    out.push_str("follow-up questions:\n");
    for q in &p.follow_up_questions {
        out.push_str(&format!("  - {q}\n"));
    }
    if !p.attempts.is_empty() {
        out.push_str("attempts:\n");
        for a in &p.attempts {
            out.push_str(&format!(
                "  - {} / {}: {}{}\n",
                a.provider,
                a.model,
                if a.ok { "ok" } else { "failed" },
                a.error.as_deref().map(|e| format!(" — {e}")).unwrap_or_default()
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_json_plan() {
        let ans =
            "Here you go:\n```json\n{\"queries\":[\"q1\",\"q2\",\"q3\"],\"follow_up_questions\":[\"f1\",\"f2\"]}\n```";
        let (q, f) = parse_plan_answer(ans).unwrap();
        assert_eq!(q, vec!["q1", "q2", "q3"]);
        assert_eq!(f, vec!["f1", "f2"]);
    }

    #[test]
    fn rejects_garbage_and_normalizes_short_plans() {
        assert!(parse_plan_answer("no json here").is_none());
        let (q, f) = normalize_plan("topic", vec!["only one".into()], vec![]);
        assert!(q.len() >= 3 && q.len() <= 5);
        assert!(f.len() >= 2 && f.len() <= 4);
    }

    #[test]
    fn extracts_chat_answer() {
        let body = r#"{"choices":[{"message":{"content":"{\"queries\":[\"a\"]}"}}]}"#;
        assert!(extract_chat_answer(body).unwrap().contains("queries"));
        assert!(extract_chat_answer(r#"{"error":{"message":"model not found"}}"#).is_err());
    }

    #[test]
    fn offline_without_fixture_falls_back_deterministically() {
        let dir = std::env::temp_dir().join(format!("rw-plan-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let plan = plan(&PlanOptions {
            data_dir: dir.clone(),
            date: "2026-01-01".into(),
            topic: "free agentic research".into(),
            offline: Some(dir.join("fixtures-missing")),
            hermes_home: dir.join("hermes"),
            profile: "researcher".into(),
        });
        assert_eq!(plan.provider, "deterministic");
        assert!(plan.queries.len() >= 3);
        assert!(plan.fallback_reason.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
