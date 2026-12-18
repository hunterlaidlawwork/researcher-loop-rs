//! `research-worker cron install`: Hermes cron job (token-free `--no-agent` script) plus a
//! systemd user timer/service fallback.

use serde::{Deserialize, Serialize};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Job name (also used for idempotency).
pub const JOB_NAME: &str = "researcher-free-loop";
/// systemd unit base name.
pub const UNIT_NAME: &str = "researcher-loop";

/// Options for `cron install`.
#[derive(Debug, Clone)]
pub struct CronInstallOptions {
    pub profile: String,
    pub profile_home: PathBuf,
    pub config_home: PathBuf,
    pub at: String,
    pub dry_run: bool,
    pub deliver: Option<String>,
    pub binary: PathBuf,
    pub data_dir: PathBuf,
    pub hermes_bin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronStep {
    pub command: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesCronResult {
    pub job_name: String,
    pub schedule: String,
    pub deliver: String,
    pub script: String,
    pub existed: bool,
    pub created: bool,
    pub command: String,
    pub output: Option<String>,
    pub list_output: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemdResult {
    pub service_path: String,
    pub timer_path: String,
    pub service_content: String,
    pub timer_content: String,
    pub enabled: bool,
    pub active: Option<String>,
    pub list_timers: Option<String>,
    pub steps: Vec<CronStep>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronReport {
    pub ok: bool,
    pub dry_run: bool,
    pub profile: String,
    pub at: String,
    pub script_path: String,
    pub script_content: String,
    pub deliver: String,
    pub hermes_cron: HermesCronResult,
    pub systemd: SystemdResult,
    pub notes: Vec<String>,
}

/// Parse `HH:MM` into `(hour, minute)`.
pub fn parse_at(at: &str) -> Result<(u32, u32), String> {
    let (h, m) = at.split_once(':').ok_or_else(|| format!("invalid --at {at:?}: expected HH:MM"))?;
    let h: u32 = h.parse().map_err(|_| format!("invalid hour in --at {at:?}"))?;
    let m: u32 = m.parse().map_err(|_| format!("invalid minute in --at {at:?}"))?;
    if h > 23 || m > 59 {
        return Err(format!("invalid --at {at:?}: hour 0-23, minute 0-59"));
    }
    Ok((h, m))
}

/// Cron expression for a daily time.
pub fn cron_expr(h: u32, m: u32) -> String {
    format!("{m} {h} * * *")
}

/// systemd OnCalendar expression staggered after the Hermes cron time.
pub fn systemd_calendar(h: u32, m: u32) -> String {
    let total = h * 60 + m + 15;
    let hh = (total / 60) % 24;
    let mm = total % 60;
    format!("*-*-* {hh:02}:{mm:02}:00")
}

/// The token-free daily script shared by the Hermes cron job and the systemd timer.
pub fn daily_script(binary: &Path, data_dir: &Path) -> String {
    let bin = binary.to_string_lossy();
    let lib = data_dir.join("library");
    let lib_s = lib.to_string_lossy();
    let lines = [
        "#!/usr/bin/env bash".to_string(),
        "# Token-free daily research loop: run the free research worker, teach LittleBit, print today's digest."
            .to_string(),
        "set -u".to_string(),
        format!("BIN=\"{bin}\""),
        "\"$BIN\" run || exit 1".to_string(),
        "\"$BIN\" teach".to_string(),
        "day=$(date +%F)".to_string(),
        format!("digest=\"{lib_s}/$day/digest.md\""),
        "if [ -f \"$digest\" ]; then".to_string(),
        "  echo".to_string(),
        "  cat \"$digest\"".to_string(),
        "fi".to_string(),
    ];
    format!("{}\n", lines.join("\n"))
}

pub fn service_content(script_path: &Path) -> String {
    format!(
        "[Unit]\n\
Description=Researcher free research loop (research-worker run + teach)\n\
After=network-online.target\n\
\n\
[Service]\n\
Type=oneshot\n\
ExecStart={script}\n\
",
        script = script_path.display()
    )
}

pub fn timer_content(calendar: &str) -> String {
    format!(
        "[Unit]\n\
Description=Daily researcher free research loop\n\
\n\
[Timer]\n\
OnCalendar={calendar}\n\
Persistent=true\n\
Unit={UNIT_NAME}.service\n\
\n\
[Install]\n\
WantedBy=timers.target\n"
    )
}

fn run_cmd(program: &str, args: &[&str]) -> CronStep {
    let command = format!("{program} {}", args.join(" "));
    match Command::new(program).args(args).output() {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout).to_string();
            let stderr = String::from_utf8_lossy(&o.stderr).to_string();
            let ok = o.status.success();
            CronStep {
                command,
                ok,
                output: Some(crate::http::snippet(if stdout.trim().is_empty() { &stderr } else { &stdout }, 1200)),
            }
        }
        Err(e) => CronStep { command, ok: false, output: Some(format!("cannot run {program}: {e}")) },
    }
}

/// Detect a usable delivery target for this profile: signal when the profile gateway lists it,
/// otherwise `local` (no messaging platform configured).
pub fn detect_deliver(profile: &str, hermes_bin: &str) -> String {
    match Command::new(hermes_bin).args(["-p", profile, "send", "--list"]).output() {
        Ok(o) => {
            let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            let l = text.to_lowercase();
            if l.contains("signal") && !l.contains("no messaging platforms configured") {
                "signal".to_string()
            } else {
                "local".to_string()
            }
        }
        Err(_) => "local".to_string(),
    }
}

fn job_names_in_file(jobs_file: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(jobs_file) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let arr = v.get("jobs").and_then(|j| j.as_array()).cloned().or_else(|| v.as_array().cloned()).unwrap_or_default();
    arr.iter().filter_map(|j| j.get("name").and_then(|n| n.as_str()).map(str::to_string)).collect()
}

/// Install the Hermes cron job and systemd user units.
pub fn install(opts: &CronInstallOptions) -> CronReport {
    let mut notes: Vec<String> = Vec::new();
    let (h, m) = match parse_at(&opts.at) {
        Ok(v) => v,
        Err(e) => {
            return CronReport {
                ok: false,
                dry_run: opts.dry_run,
                profile: opts.profile.clone(),
                at: opts.at.clone(),
                script_path: String::new(),
                script_content: String::new(),
                deliver: "local".into(),
                hermes_cron: HermesCronResult {
                    job_name: JOB_NAME.into(),
                    schedule: String::new(),
                    deliver: "local".into(),
                    script: String::new(),
                    existed: false,
                    created: false,
                    command: String::new(),
                    output: None,
                    list_output: None,
                    error: Some(e.clone()),
                },
                systemd: SystemdResult {
                    service_path: String::new(),
                    timer_path: String::new(),
                    service_content: String::new(),
                    timer_content: String::new(),
                    enabled: false,
                    active: None,
                    list_timers: None,
                    steps: Vec::new(),
                    error: Some(e),
                },
                notes,
            };
        }
    };
    let cron_schedule = cron_expr(h, m);
    let calendar = systemd_calendar(h, m);
    let deliver = opts.deliver.clone().unwrap_or_else(|| detect_deliver(&opts.profile, &opts.hermes_bin));
    let script_path = opts.profile_home.join(&opts.profile).join("scripts").join("researcher-loop-daily.sh");
    let script_content = daily_script(&opts.binary, &opts.data_dir);
    let service_path = opts.config_home.join("systemd/user").join(format!("{UNIT_NAME}.service"));
    let timer_path = opts.config_home.join("systemd/user").join(format!("{UNIT_NAME}.timer"));
    let service = service_content(&script_path);
    let timer = timer_content(&calendar);
    let jobs_file = opts.profile_home.join(&opts.profile).join("cron").join("jobs.json");

    let create_args: Vec<String> = vec![
        "-p".into(),
        opts.profile.clone(),
        "cron".into(),
        "create".into(),
        cron_schedule.clone(),
        "--name".into(),
        JOB_NAME.into(),
        "--no-agent".into(),
        "--script".into(),
        "researcher-loop-daily.sh".into(),
        "--deliver".into(),
        deliver.clone(),
    ];
    let display_args: Vec<String> = create_args
        .iter()
        .map(|a| if a.contains(' ') || a.contains('*') { format!("'{}'", a) } else { a.clone() })
        .collect();
    let create_cmd_string = format!("{} {}", opts.hermes_bin, display_args.join(" "));

    if opts.dry_run {
        notes.push(format!("dry-run: would write {}", script_path.display()));
        notes.push(format!("dry-run: would write {} and {}", service_path.display(), timer_path.display()));
        notes.push(format!("dry-run: would run {create_cmd_string}"));
        notes.push(
            "dry-run: would run systemctl --user daemon-reload && systemctl --user enable --now researcher-loop.timer"
                .into(),
        );
        return CronReport {
            ok: true,
            dry_run: true,
            profile: opts.profile.clone(),
            at: opts.at.clone(),
            script_path: script_path.to_string_lossy().to_string(),
            script_content,
            deliver: deliver.clone(),
            hermes_cron: HermesCronResult {
                job_name: JOB_NAME.into(),
                schedule: cron_schedule,
                deliver,
                script: "researcher-loop-daily.sh".into(),
                existed: false,
                created: false,
                command: create_cmd_string,
                output: None,
                list_output: None,
                error: None,
            },
            systemd: SystemdResult {
                service_path: service_path.to_string_lossy().to_string(),
                timer_path: timer_path.to_string_lossy().to_string(),
                service_content: service,
                timer_content: timer,
                enabled: false,
                active: None,
                list_timers: None,
                steps: Vec::new(),
                error: None,
            },
            notes,
        };
    }

    // --- Files: script + systemd units.
    let mut systemd_steps: Vec<CronStep> = Vec::new();
    let mut systemd_error: Option<String> = None;
    let file_write = |path: &Path, content: &str, mode: Option<u32>| -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
        }
        fs::write(path, content).map_err(|e| format!("writing {}: {e}", path.display()))?;
        #[cfg(unix)]
        if let Some(m) = mode {
            fs::set_permissions(path, fs::Permissions::from_mode(m))
                .map_err(|e| format!("chmod {}: {e}", path.display()))?;
        }
        #[cfg(not(unix))]
        let _ = mode;
        Ok(())
    };
    if let Err(e) = file_write(&script_path, &script_content, Some(0o755)) {
        systemd_error = Some(e);
    }
    if let Err(e) = file_write(&service_path, &service, None) {
        systemd_error.get_or_insert(e);
    }
    if let Err(e) = file_write(&timer_path, &timer, None) {
        systemd_error.get_or_insert(e);
    }

    // --- Hermes cron job.
    let existed = job_names_in_file(&jobs_file).iter().any(|n| n == JOB_NAME);
    let mut hermes_cron = HermesCronResult {
        job_name: JOB_NAME.into(),
        schedule: cron_schedule.clone(),
        deliver: deliver.clone(),
        script: "researcher-loop-daily.sh".into(),
        existed,
        created: false,
        command: create_cmd_string.clone(),
        output: None,
        list_output: None,
        error: None,
    };
    if existed {
        notes.push(format!("cron job {JOB_NAME:?} already exists in profile {}; left unchanged", opts.profile));
    } else {
        let args_refs: Vec<&str> = create_args.iter().map(|s| s.as_str()).collect();
        match Command::new(&opts.hermes_bin).args(&args_refs).output() {
            Ok(o) => {
                let stdout = String::from_utf8_lossy(&o.stdout).to_string();
                let stderr = String::from_utf8_lossy(&o.stderr).to_string();
                hermes_cron.output =
                    Some(crate::http::snippet(if stdout.trim().is_empty() { &stderr } else { &stdout }, 1200));
                if o.status.success() {
                    hermes_cron.created = true;
                } else {
                    hermes_cron.error =
                        Some(format!("exit {}: {}", o.status.code().unwrap_or(-1), crate::http::snippet(&stderr, 400)));
                }
            }
            Err(e) => hermes_cron.error = Some(format!("cannot run {}: {e}", opts.hermes_bin)),
        }
    }
    match Command::new(&opts.hermes_bin).args(["-p", &opts.profile, "cron", "list"]).output() {
        Ok(o) => {
            let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            hermes_cron.list_output = Some(text.trim().to_string());
        }
        Err(e) => notes.push(format!("could not list Hermes cron jobs: {e}")),
    }

    // --- systemd apply + verify.
    let mut enabled = false;
    let mut active = None;
    let mut list_timers = None;
    if systemd_error.is_none() {
        let reload = run_cmd("systemctl", &["--user", "daemon-reload"]);
        let reload_ok = reload.ok;
        systemd_steps.push(reload);
        if reload_ok {
            let enable = run_cmd("systemctl", &["--user", "enable", "--now", &format!("{UNIT_NAME}.timer")]);
            enabled = enable.ok;
            systemd_steps.push(enable);
            let act = run_cmd("systemctl", &["--user", "is-active", &format!("{UNIT_NAME}.timer")]);
            active = act.output.clone();
            systemd_steps.push(act);
            let lt = run_cmd("systemctl", &["--user", "list-timers", "--all", "--no-pager"]);
            if let Some(out) = &lt.output {
                let hit = out.lines().find(|l| l.contains(&format!("{UNIT_NAME}.timer"))).map(str::to_string);
                list_timers = hit.or_else(|| Some("researcher-loop.timer not listed".to_string()));
            }
            systemd_steps.push(lt);
        } else {
            systemd_error = Some("systemctl --user daemon-reload failed".into());
        }
    }

    let cron_ok = hermes_cron.existed || hermes_cron.created;
    let ok = cron_ok && systemd_error.is_none() && enabled;
    CronReport {
        ok,
        dry_run: false,
        profile: opts.profile.clone(),
        at: opts.at.clone(),
        script_path: script_path.to_string_lossy().to_string(),
        script_content,
        deliver,
        hermes_cron,
        systemd: SystemdResult {
            service_path: service_path.to_string_lossy().to_string(),
            timer_path: timer_path.to_string_lossy().to_string(),
            service_content: service,
            timer_content: timer,
            enabled,
            active,
            list_timers,
            steps: systemd_steps,
            error: systemd_error,
        },
        notes,
    }
}

/// Human output.
pub fn render_cron(r: &CronReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "research-worker cron install — profile {} — at {} — {}\n",
        r.profile,
        r.at,
        if r.dry_run { "DRY RUN" } else { "applied" }
    ));
    out.push_str(&format!("script: {}\n", r.script_path));
    out.push_str(&format!("deliver: {}\n", r.deliver));
    out.push_str(&format!(
        "hermes cron [{}{}]: {} (schedule {})\n",
        r.hermes_cron.job_name,
        if r.hermes_cron.existed {
            ", existed"
        } else if r.hermes_cron.created {
            ", created"
        } else {
            ", not created"
        },
        if r.dry_run { "would create/skip" } else { "applied" },
        r.hermes_cron.schedule
    ));
    if let Some(e) = &r.hermes_cron.error {
        out.push_str(&format!("  cron error: {e}\n"));
    }
    out.push_str(&format!(
        "systemd: {} + {} (enabled: {}, active: {})\n",
        r.systemd.service_path,
        r.systemd.timer_path,
        r.systemd.enabled,
        r.systemd.active.as_deref().unwrap_or("n/a").trim()
    ));
    if let Some(e) = &r.systemd.error {
        out.push_str(&format!("  systemd error: {e}\n"));
    }
    if let Some(lt) = &r.systemd.list_timers {
        out.push_str(&format!("  timer: {lt}\n"));
    }
    for n in &r.notes {
        out.push_str(&format!("note: {n}\n"));
    }
    if r.dry_run {
        out.push_str("\n--- script ---\n");
        out.push_str(&r.script_content);
        out.push_str("\n--- service ---\n");
        out.push_str(&r.systemd.service_content);
        out.push_str("\n--- timer ---\n");
        out.push_str(&r.systemd.timer_content);
    } else if let Some(l) = &r.hermes_cron.list_output {
        out.push_str("\n--- hermes cron list ---\n");
        out.push_str(l);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_at_and_schedules() {
        assert_eq!(parse_at("07:30").unwrap(), (7, 30));
        assert_eq!(cron_expr(7, 30), "30 7 * * *");
        assert_eq!(systemd_calendar(7, 30), "*-*-* 07:45:00");
        assert_eq!(systemd_calendar(23, 50), "*-*-* 00:05:00");
        assert!(parse_at("25:00").is_err());
        assert!(parse_at("7.30").is_err());
    }

    #[test]
    fn script_and_units_are_token_free() {
        let s = daily_script(Path::new("/x/research-worker"), Path::new("/d"));
        assert!(s.contains("BIN=\"/x/research-worker\""));
        assert!(s.contains("\"$BIN\" run || exit 1"));
        assert!(s.contains("\"$BIN\" teach"));
        assert!(s.contains("digest.md"));
        let svc = service_content(Path::new("/p/scripts/x.sh"));
        assert!(svc.contains("ExecStart=/p/scripts/x.sh"));
        let t = timer_content("*-*-* 07:45:00");
        assert!(t.contains("OnCalendar=*-*-* 07:45:00"));
    }
}
