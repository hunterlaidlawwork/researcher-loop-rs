//! Free research worker.
//!
//! `research-worker` turns a research topic into a cited markdown digest, per-item notes and
//! an extractive LittleBit-compatible JSONL dataset using free public APIs only: BluePages
//! free-priced skills, arXiv, OpenAlex, Semantic Scholar, Crossref, PubMed, Hugging Face,
//! GitHub and Wikipedia. `plan` expands a topic with a free LLM seat (keyless OVHcloud,
//! OpenRouter free model when a key exists, or `free-council`) and falls back to deterministic
//! queries. `teach` rebuilds the researcher LittleBit pack, stages the dataset and runs
//! `littlebit distill build`. `cron install` wires a Hermes cron job and a systemd user timer.
//! No paid API and no x402 payment is ever made.

pub mod adapters;
pub mod config;
pub mod cron;
pub mod dataset;
pub mod date;
pub mod dedupe;
pub mod digest;
pub mod envfile;
pub mod http;
pub mod models;
pub mod planner;
pub mod runner;
pub mod teach;
