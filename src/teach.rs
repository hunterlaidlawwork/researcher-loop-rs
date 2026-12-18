//! `research-worker teach`: rebuild the researcher LittleBit pack, copy today's dataset into
//! the LittleBit / profile dataset dirs, stage it and run `littlebit distill build`.
//! Training itself is never faked: if no GGUF trainer is available the next step is recorded.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Options for `teach`.
#[derive(Debug, Clone)]
pub struct TeachOptions {
    pub data_dir: PathBuf,
    pub date: String,
    pub profile: String,
    pub littlebit_root: PathBuf,
    pub hermes_home: PathBuf,
    pub compound: Option<String>,
}

/// One command step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub command: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A file copy performed by `teach`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopyRecord {
    pub from: String,
    pub to: String,
    pub bytes: u64,
}

/// Training readiness (never fabricated).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingStatus {
    pub attempted: bool,
    pub llama_server: Option<String>,
    pub llama_finetune: Option<String>,
    pub gguf_models_found: usize,
    pub next_step: String,
}

/// Full teach report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeachReport {
    pub ok: bool,
    pub date: String,
    pub profile: String,
    pub dataset_source: String,
    pub steps: Vec<Step>,
    pub copies: Vec<CopyRecord>,
    pub distill_out: Option<String>,
    pub compound: Option<Step>,
    pub training: TrainingStatus,
    pub report_path: String,
    pub error: Option<String>,
}

fn json_summary(stdout: &str) -> Option<Value> {
    serde_json::from_str::<Value>(stdout.trim()).ok()
}

fn run_step(name: &str, program: &str, args: &[String]) -> Step {
    let command = format!("{program} {}", args.join(" "));
    match Command::new(program).args(args).output() {
        Ok(o) => {
            let ok = o.status.success();
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            let detail = if !stdout.trim().is_empty() {
                Some(crate::http::snippet(&stdout, 600))
            } else if !stderr.trim().is_empty() {
                Some(crate::http::snippet(&stderr, 600))
            } else {
                None
            };
            let error = if ok {
                None
            } else {
                Some(format!(
                    "exit {}: {}",
                    o.status.code().unwrap_or(-1),
                    crate::http::snippet(if stderr.trim().is_empty() { &stdout } else { &stderr }, 300)
                ))
            };
            Step { name: name.to_string(), command, ok, detail, error }
        }
        Err(e) => Step {
            name: name.to_string(),
            command,
            ok: false,
            detail: None,
            error: Some(format!("cannot run {program}: {e}")),
        },
    }
}

fn copy_file(from: &Path, to: &Path) -> Result<CopyRecord, String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
    }
    let bytes = std::fs::copy(from, to).map_err(|e| format!("copy {} -> {}: {e}", from.display(), to.display()))?;
    Ok(CopyRecord { from: from.to_string_lossy().to_string(), to: to.to_string_lossy().to_string(), bytes })
}

/// Locate a llama.cpp binary in PATH or common local app folders.
pub fn find_binary(name: &str) -> Option<String> {
    if let Ok(paths) = std::env::var("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p.to_string_lossy().to_string());
            }
        }
    }
    let home = crate::envfile::home_dir();
    for rel in [format!("apps/llama.cpp/{name}"), format!("apps/llama-cuda/{name}"), format!(".local/bin/{name}")] {
        let p = home.join(rel);
        if p.is_file() {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}

fn count_gguf(root: &Path) -> usize {
    let mut n = 0usize;
    let mut dirs = vec![root.join("models"), crate::envfile::home_dir().join("models")];
    dirs.dedup();
    for d in dirs {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                if e.path().extension().and_then(|x| x.to_str()) == Some("gguf") {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Run the teach pipeline.
pub fn teach(opts: &TeachOptions) -> TeachReport {
    let dataset_source = opts.data_dir.join("datasets").join(format!("researcher-{}.jsonl", opts.date));
    let report_path = opts.data_dir.join("teach").join(format!("teach-{}.json", opts.date));
    let lb_root_s = opts.littlebit_root.to_string_lossy().to_string();
    let profiles_dir = opts.hermes_home.join("profiles");

    let base_training = TrainingStatus {
        attempted: false,
        llama_server: find_binary("llama-server"),
        llama_finetune: find_binary("llama-finetune"),
        gguf_models_found: count_gguf(&opts.littlebit_root),
        next_step: String::new(),
    };

    if !dataset_source.is_file() {
        let mut report = TeachReport {
            ok: false,
            date: opts.date.clone(),
            profile: opts.profile.clone(),
            dataset_source: dataset_source.to_string_lossy().to_string(),
            steps: Vec::new(),
            copies: Vec::new(),
            distill_out: None,
            compound: None,
            training: base_training,
            report_path: report_path.to_string_lossy().to_string(),
            error: Some(format!("dataset not found: {} (run `research-worker run` first)", dataset_source.display())),
        };
        report.training.next_step =
            "Run `research-worker run` to create the dataset, then `research-worker teach`.".to_string();
        let _ = write_report(&report_path, &report);
        return report;
    }

    let mut steps: Vec<Step> = Vec::new();
    let mut copies: Vec<CopyRecord> = Vec::new();
    let mut error: Option<String> = None;

    // 1. Rebuild the researcher pack from the profile's skills.
    let rebuild = run_step(
        "packs from-profile",
        "littlebit",
        &[
            "--root".into(),
            lb_root_s.clone(),
            "packs".into(),
            "from-profile".into(),
            opts.profile.clone(),
            "--profile-home".into(),
            profiles_dir.to_string_lossy().to_string(),
            "--force".into(),
        ],
    );
    if let Some(v) = rebuild.detail.as_deref().and_then(json_summary) {
        if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
            // detail is already the JSON snippet; keep it
            let _ = v;
        }
    }
    if !rebuild.ok {
        error
            .get_or_insert_with(|| format!("packs from-profile failed: {}", rebuild.error.clone().unwrap_or_default()));
    }
    steps.push(rebuild);

    // 2. Copy today's dataset into the LittleBit staged dataset dir, the distill teacher file,
    //    and the profile knowledge/littlebit dir.
    let staged_primary =
        opts.littlebit_root.join("littlebit3").join("datasets").join(format!("researcher-{}.jsonl", opts.date));
    let staged_teacher = opts.littlebit_root.join("littlebit3").join("datasets").join("pack_researcher_research.jsonl");
    let profile_copy = profiles_dir
        .join(&opts.profile)
        .join("knowledge")
        .join("littlebit")
        .join(format!("researcher-{}.jsonl", opts.date));
    let mut copy_ok = true;
    for (from, to) in [
        (dataset_source.as_path(), staged_primary.as_path()),
        (dataset_source.as_path(), staged_teacher.as_path()),
        (dataset_source.as_path(), profile_copy.as_path()),
    ] {
        match copy_file(from, to) {
            Ok(c) => copies.push(c),
            Err(e) => {
                copy_ok = false;
                error.get_or_insert_with(|| e.clone());
                steps.push(Step {
                    name: "copy dataset".into(),
                    command: format!("copy {} -> {}", from.display(), to.display()),
                    ok: false,
                    detail: None,
                    error: Some(e),
                });
            }
        }
    }
    if copy_ok {
        let total: u64 = copies.iter().map(|c| c.bytes).sum();
        steps.push(Step {
            name: "copy dataset".into(),
            command: "copy dataset -> littlebit3/datasets, pack_researcher_research.jsonl, profile knowledge/littlebit"
                .into(),
            ok: true,
            detail: Some(format!("{} copies, {} bytes total", copies.len(), total)),
            error: None,
        });
    }

    // 3. Stage the researcher pack examples (writes pack_researcher.jsonl).
    let install = run_step(
        "packs install",
        "littlebit",
        &["--root".into(), lb_root_s.clone(), "packs".into(), "install".into(), opts.profile.clone()],
    );
    if !install.ok {
        copy_ok = false;
        error.get_or_insert_with(|| format!("packs install failed: {}", install.error.clone().unwrap_or_default()));
    }
    steps.push(install);

    // 4. Build the combined ChatML dataset (researcher pack + research rows).
    let out_dir = opts.littlebit_root.join("datasets");
    let _ = std::fs::create_dir_all(&out_dir);
    let distill_out = out_dir.join(format!("researcher-{}.jsonl", opts.date));
    let packs_arg = format!("{},researcher_research", opts.profile);
    let profile_db = profiles_dir.join(&opts.profile).join("state.db");
    let distill = run_step(
        "distill build",
        "littlebit",
        &[
            "--root".into(),
            lb_root_s.clone(),
            "distill".into(),
            "build".into(),
            "--out".into(),
            distill_out.to_string_lossy().to_string(),
            "--db".into(),
            profile_db.to_string_lossy().to_string(),
            "--scope".into(),
            "parts".into(),
            "--packs".into(),
            packs_arg,
            "--no-curriculum".into(),
        ],
    );
    if !distill.ok {
        error.get_or_insert_with(|| format!("distill build failed: {}", distill.error.clone().unwrap_or_default()));
    }
    steps.push(distill);

    // 5. Optional compound build with an existing pack.
    let mut compound_step = None;
    if let Some(existing) = &opts.compound {
        if existing.trim().is_empty() || existing.trim() == opts.profile {
            error.get_or_insert_with(|| "--compound needs a different existing pack id".to_string());
        } else {
            let st = run_step(
                "compound build",
                "littlebit",
                &[
                    "--root".into(),
                    lb_root_s.clone(),
                    "compound".into(),
                    "build".into(),
                    "--name".into(),
                    "researcher-compound".into(),
                    "--packs".into(),
                    format!("{},{}", opts.profile, existing.trim()),
                    "--force".into(),
                ],
            );
            if !st.ok {
                error.get_or_insert_with(|| format!("compound build failed: {}", st.error.clone().unwrap_or_default()));
            }
            compound_step = Some(st);
        }
    }

    let distill_ok = steps.iter().find(|s| s.name == "distill build").map(|s| s.ok).unwrap_or(false);
    let rebuild_ok = steps.iter().find(|s| s.name == "packs from-profile").map(|s| s.ok).unwrap_or(false);
    let ok = rebuild_ok && copy_ok && distill_ok && compound_step.as_ref().map(|s| s.ok).unwrap_or(true);

    let mut training = base_training;
    training.next_step = training_next_step(&distill_out, &training);
    let report = TeachReport {
        ok,
        date: opts.date.clone(),
        profile: opts.profile.clone(),
        dataset_source: dataset_source.to_string_lossy().to_string(),
        steps,
        copies,
        distill_out: if distill_ok { Some(distill_out.to_string_lossy().to_string()) } else { None },
        compound: compound_step,
        training,
        report_path: report_path.to_string_lossy().to_string(),
        error,
    };
    let _ = write_report(&report_path, &report);
    report
}

fn training_next_step(distill_out: &Path, t: &TrainingStatus) -> String {
    let mut s = format!(
        "No model was trained by this run. Dataset: {}. Training needs a GGUF + llama.cpp-compatible trainer.",
        distill_out.display()
    );
    if t.llama_finetune.is_none() {
        s.push_str(" No llama-finetune binary was found.");
    }
    if t.llama_server.is_none() {
        s.push_str(" No llama-server binary was found (install llama.cpp).");
    } else if t.gguf_models_found == 0 {
        s.push_str(" llama-server is present but no GGUF model files were found.");
    } else {
        s.push_str(&format!(
            " llama-server is present and {} GGUF model(s) were found; train a student GGUF, then `littlebit runtime start <model>.gguf`.",
            t.gguf_models_found
        ));
    }
    s
}

fn write_report(path: &Path, report: &TeachReport) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    std::fs::write(path, format!("{body}\n")).map_err(|e| e.to_string())
}

/// Human-readable output for `teach`.
pub fn render_teach(r: &TeachReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("research-worker teach — {} — profile {}\n", r.date, r.profile));
    out.push_str(&format!("dataset source: {}\n", r.dataset_source));
    for s in &r.steps {
        out.push_str(&format!("[{}] {}\n  $ {}\n", if s.ok { "ok" } else { "FAIL" }, s.name, s.command));
        if let Some(e) = &s.error {
            out.push_str(&format!("  error: {e}\n"));
        } else if let Some(d) = &s.detail {
            out.push_str(&format!("  {d}\n"));
        }
    }
    if !r.copies.is_empty() {
        out.push_str(&format!("copies: {}\n", r.copies.len()));
        for c in &r.copies {
            out.push_str(&format!("  {} -> {} ({} bytes)\n", c.from, c.to, c.bytes));
        }
    }
    if let Some(c) = &r.compound {
        out.push_str(&format!(
            "[{}] compound build\n  {}\n",
            if c.ok { "ok" } else { "FAIL" },
            c.detail.clone().or(c.error.clone()).unwrap_or_default()
        ));
    }
    out.push_str(&format!("distill output: {}\n", r.distill_out.clone().unwrap_or_else(|| "none".into())));
    out.push_str(&format!("training attempted: {}\n", r.training.attempted));
    out.push_str(&format!("next step: {}\n", r.training.next_step));
    out.push_str(&format!("report: {}\n", r.report_path));
    if let Some(e) = &r.error {
        out.push_str(&format!("error: {e}\n"));
    }
    out
}
