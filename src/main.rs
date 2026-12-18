//! CLI for `research-worker`.

use clap::{Args, Parser, Subcommand};
use research_worker::config;
use research_worker::cron::{self, CronInstallOptions};
use research_worker::envfile;
use research_worker::planner::{self, PlanOptions};
use research_worker::runner::{self, RunOptions};
use research_worker::teach::{self, TeachOptions};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "research-worker",
    version,
    about = "Free research worker: BluePages free skills + open science APIs, free LLM query planning, LittleBit dataset/teach, Hermes cron + systemd timer"
)]
struct Cli {
    /// Data root (default: $RESEARCH_WORKER_DATA_DIR or ~/.local/share/researcher-loop)
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// Hermes home (default: ~/.hermes)
    #[arg(long, global = true)]
    hermes_home: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Query free sources for topics, dedupe, write digest/notes and dataset rows
    Run(RunArgs),
    /// Expand a topic into 3-5 search queries + follow-up questions with a free LLM seat
    Plan(PlanArgs),
    /// Rebuild the researcher LittleBit pack, stage the dataset and run distill build
    Teach(TeachArgs),
    /// Hermes cron and systemd timer installation
    Cron {
        #[command(subcommand)]
        cmd: CronCmd,
    },
}

#[derive(Args, Debug)]
struct RunArgs {
    /// Topic to research; repeatable
    #[arg(long = "topic", action = clap::ArgAction::Append)]
    topics: Vec<String>,
    /// File with one topic per line
    #[arg(long)]
    topics_file: Option<PathBuf>,
    /// Results per source per topic
    #[arg(long, default_value_t = config::DEFAULT_PER_SOURCE)]
    per_source: usize,
    /// Directory of fixture files; disables network access
    #[arg(long)]
    offline_fixtures: Option<PathBuf>,
    /// Print the machine-readable report
    #[arg(long)]
    json: bool,
    /// Date override (YYYY-MM-DD or "today")
    #[arg(long)]
    date: Option<String>,
}

#[derive(Args, Debug)]
struct PlanArgs {
    /// Topic to plan; default is today's rotated topic
    #[arg(long)]
    topic: Option<String>,
    /// Print plan JSON
    #[arg(long)]
    json: bool,
    /// Date override
    #[arg(long)]
    date: Option<String>,
    /// Directory of fixtures; disables network access
    #[arg(long)]
    offline_fixtures: Option<PathBuf>,
    /// Hermes profile for env key lookup
    #[arg(long, default_value = "researcher")]
    profile: String,
}

#[derive(Args, Debug)]
struct TeachArgs {
    /// Hermes profile whose pack is rebuilt
    #[arg(long, default_value = "researcher")]
    profile: String,
    /// Date override (YYYY-MM-DD or "today")
    #[arg(long)]
    date: Option<String>,
    /// LittleBit project root (default: $LITTLEBIT_ROOT or ~/.local/share/littlebit)
    #[arg(long)]
    littlebit_root: Option<PathBuf>,
    /// Also build a compound pack named researcher-compound with this existing pack
    #[arg(long)]
    compound: Option<String>,
    /// Print the machine-readable report
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand, Debug)]
enum CronCmd {
    /// Install the daily Hermes cron job and systemd user timer
    Install(CronInstallArgs),
}

#[derive(Args, Debug)]
struct CronInstallArgs {
    /// Daily time HH:MM (local)
    #[arg(long, default_value = "07:30")]
    at: String,
    /// Hermes profile for the cron job
    #[arg(long, default_value = "researcher")]
    profile: String,
    /// Profiles directory (default: ~/.hermes/profiles)
    #[arg(long)]
    profile_home: Option<PathBuf>,
    /// XDG config home (default: ~/.config)
    #[arg(long)]
    config_home: Option<PathBuf>,
    /// Print planned actions and files without writing
    #[arg(long)]
    dry_run: bool,
    /// Delivery target override (default: signal when listed, else local)
    #[arg(long)]
    deliver: Option<String>,
    /// Path to the research-worker binary used by the script
    #[arg(long)]
    binary: Option<PathBuf>,
    /// Print JSON report
    #[arg(long)]
    json: bool,
}

fn resolve_data_dir(cli: &Cli) -> PathBuf {
    if let Some(d) = &cli.data_dir {
        return d.clone();
    }
    if let Ok(d) = std::env::var("RESEARCH_WORKER_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    envfile::home_dir().join(".local/share/researcher-loop")
}

fn resolve_hermes_home(cli: &Cli) -> PathBuf {
    cli.hermes_home.clone().unwrap_or_else(|| envfile::home_dir().join(".hermes"))
}

fn resolve_littlebit_root(arg: &Option<PathBuf>) -> PathBuf {
    if let Some(p) = arg {
        return p.clone();
    }
    if let Ok(r) = std::env::var("LITTLEBIT_ROOT") {
        if !r.trim().is_empty() {
            return PathBuf::from(r);
        }
    }
    envfile::home_dir().join(".local/share/littlebit")
}

fn resolve_binary(arg: &Option<PathBuf>) -> PathBuf {
    if let Some(b) = arg {
        return b.clone();
    }
    if let Ok(b) = std::env::var("RESEARCH_WORKER_BIN") {
        if !b.trim().is_empty() {
            return PathBuf::from(b);
        }
    }
    let installed = envfile::home_dir().join(".local/bin/research-worker");
    if installed.is_file() {
        return installed;
    }
    std::env::current_exe().unwrap_or(installed)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let data_dir = resolve_data_dir(&cli);
    let hermes_home = resolve_hermes_home(&cli);
    match cli.cmd {
        Cmd::Run(a) => {
            let date = match research_worker::date::resolve_date(a.date.as_deref()) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            };
            let mut topics: Vec<String> =
                a.topics.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
            if let Some(file) = &a.topics_file {
                match std::fs::read_to_string(file) {
                    Ok(text) => topics.extend(config::parse_topics_file(&text)),
                    Err(e) => {
                        eprintln!("cannot read topics file {}: {e}", file.display());
                        return ExitCode::from(2);
                    }
                }
            }
            if topics.is_empty() {
                topics.push(config::topic_for_day(&date).to_string());
            }
            if a.per_source == 0 {
                eprintln!("--per-source must be at least 1");
                return ExitCode::from(2);
            }
            let report = runner::run(&RunOptions {
                data_dir,
                date,
                topics,
                per_source: a.per_source,
                offline: a.offline_fixtures,
            });
            if a.json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
            } else {
                print!("{}", runner::render_report(&report));
            }
            if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Cmd::Plan(a) => {
            let date = match research_worker::date::resolve_date(a.date.as_deref()) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            };
            let topic =
                a.topic.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| config::topic_for_day(&date).to_string());
            let plan = planner::plan(&PlanOptions {
                data_dir: data_dir.clone(),
                date,
                topic,
                offline: a.offline_fixtures,
                hermes_home,
                profile: a.profile,
            });
            let save = planner::save_plan(&plan, &data_dir);
            if a.json {
                println!("{}", serde_json::to_string_pretty(&plan).unwrap_or_default());
                if let Ok((dated, latest)) = &save {
                    eprintln!("saved: {} and {}", dated.display(), latest.display());
                }
            } else {
                print!("{}", planner::render_plan(&plan));
                match save {
                    Ok((dated, latest)) => {
                        println!("saved: {}", dated.display());
                        println!("latest: {}", latest.display());
                    }
                    Err(e) => eprintln!("plan save failed: {e}"),
                }
            }
            ExitCode::SUCCESS
        }
        Cmd::Teach(a) => {
            let date = match research_worker::date::resolve_date(a.date.as_deref()) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            };
            let littlebit_root = resolve_littlebit_root(&a.littlebit_root);
            let report = teach::teach(&TeachOptions {
                data_dir,
                date,
                profile: a.profile,
                littlebit_root,
                hermes_home,
                compound: a.compound,
            });
            if a.json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
            } else {
                print!("{}", teach::render_teach(&report));
            }
            if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Cmd::Cron { cmd } => match cmd {
            CronCmd::Install(a) => {
                let profile_home = a.profile_home.clone().unwrap_or_else(|| hermes_home.join("profiles"));
                let config_home = a.config_home.clone().unwrap_or_else(|| {
                    std::env::var("XDG_CONFIG_HOME")
                        .ok()
                        .filter(|p| !p.is_empty())
                        .map(PathBuf::from)
                        .unwrap_or_else(|| envfile::home_dir().join(".config"))
                });
                let hermes_bin = std::env::var("HERMES_BIN").unwrap_or_else(|_| "hermes".to_string());
                let report = cron::install(&CronInstallOptions {
                    profile: a.profile,
                    profile_home,
                    config_home,
                    at: a.at,
                    dry_run: a.dry_run,
                    deliver: a.deliver,
                    binary: resolve_binary(&a.binary),
                    data_dir,
                    hermes_bin,
                });
                if a.json {
                    println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
                } else {
                    print!("{}", cron::render_cron(&report));
                }
                if report.ok {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                }
            }
        },
    }
}
