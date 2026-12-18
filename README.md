<div align="center">

<pre>
█▀█ █▀▀ █▀ █▀▀ █▀█ █▀█ █▀▀ █░█ █▀▀ █▀█
█▀▄ ██▄ ▄█ ██▄ █▀█ █▀█ ██▄ █▀█ ██▄ █▀▄
</pre>

**Free research worker: cited digests, extractive LittleBit datasets, free LLM planning, zero paid APIs.**

[![Rust](https://img.shields.io/badge/rust-2021-orange?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![CI](https://img.shields.io/github/actions/workflow/status/hunterlaidlawwork/researcher-loop-rs/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/hunterlaidlawwork/researcher-loop-rs/actions/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
[![platform](https://img.shields.io/badge/platform-Linux%20x86__64-9aa7b4?style=flat-square&logo=linux&logoColor=white)](#requirements)
[![sources](https://img.shields.io/badge/free%20sources-9-2ea043?style=flat-square)](#sources)
[![paid APIs](https://img.shields.io/badge/paid%20APIs-none-8a5cf6?style=flat-square)](#free-only-by-construction)
[![version](https://img.shields.io/badge/version-0.1.0-informational?style=flat-square)](https://github.com/hunterlaidlawwork/researcher-loop-rs/releases/latest)

<img src="docs/img/hero.png" alt="research-worker plan, run and teach — real measured output" width="820">

</div>

---

## What this part is

**What:** One Rust binary that turns a research topic into a cited markdown digest, per-item notes and an extractive JSONL dataset for a local LittleBit model using nine free keyless sources and free LLM seats.
**Why:** Automates daily research that feeds LittleBit training with cited, provenance-labelled rows and no paid APIs or fabricated summaries.
**Interfaces:** CLI `research-worker run --topic TEXT --per-source N`, `research-worker plan --topic TEXT`, `research-worker teach --profile researcher`, `research-worker cron install`; plugins agent skill free-research-loop, Hermes cron job researcher-free-loop, systemd user timer researcher-loop.timer
**Health:** `research-worker --version && systemctl --user is-active researcher-loop.timer`
**Depends on:** littlebit-hermes-rs · **Used by:** littlebit-hermes-rs · self-description: `stack-part.json`

## About

Research is cheap to automate and expensive to trust. `research-worker` is one Rust binary that
turns a research topic into a cited markdown digest, per-item notes and an extractive JSONL dataset
for a small local LittleBit model — using only free, keyless public APIs and free LLM seats. No paid
API, no x402 payment, no fabricated summaries.

### What you get

- **Nine free sources, best-effort per source** — BluePages free-priced skills, arXiv, OpenAlex, Semantic Scholar, Crossref, PubMed (with abstracts), Hugging Face, GitHub and Wikipedia. One failing source is reported honestly and never aborts the run.
- **BluePages discovery without paying** — the catalog is read from `/api/v1/capabilities` and cached in `docs/bluepages-free-skills.json`. The worker calls the keyless `/api/v1/invoke/<slug>` route with no payment headers; HTTP 402 and listing-token refusals are recorded as skipped paid skills.
- **Free agentic planner** — `plan` tries keyless OVHcloud AI Endpoints, OpenRouter free models when a key exists, then the `free-council` CLI; any failure falls back to deterministic queries. Plan saved as `plan.json`.
- **Dedupe by DOI/URL hash** — canonical URLs, lowercase DOIs, sha256 short ids; the same paper from arXiv, OpenAlex, Crossref and PubMed appears once.
- **Cited digest + per-item notes** — `library/<date>/digest.md` plus `library/<date>/items/<source>-<id>.md` with source URL, DOI, metadata and an extractive summary bounded to 1500 chars.
- **LittleBit dataset pipeline** — `datasets/researcher-<date>.jsonl` rows carry `instruction`, `context`, `response`, `source_url`, `provenance: extractive` and a ChatML `messages` array LittleBit `distill build` reads. `teach` rebuilds the researcher pack, stages the dataset and runs `littlebit distill build`.
- **Daily automation** — `cron install` creates the token-free Hermes cron job `researcher-free-loop` (`--no-agent --script`) on the researcher profile and enables `researcher-loop.timer` as a systemd user timer.
- **Offline tests** — every adapter parser, dedupe, dataset row, planner fallback, topic rotation and the full CLI pipeline run on checked-in fixtures with no network.

## Quick start

### Install

```sh
git clone https://github.com/hunterlaidlawwork/researcher-loop-rs.git
cd researcher-loop-rs
./install.sh                      # build, install ~/.local/bin/research-worker, copy the skill

research-worker plan --topic "free agentic research methods"
research-worker run --topic "free agentic research methods" \
  --topic "local small model distillation" --per-source 3
research-worker teach --profile researcher
research-worker cron install --dry-run
research-worker cron install --at 07:30 --profile researcher
```

### Requirements

Linux x86_64, Rust (2021 edition) to build, `curl` only for the prebuilt fallback
path. `plan` works without any key (keyless OVHcloud; `free-council` optional). `teach` needs
`littlebit` on `PATH`; `cron install` needs `hermes` and `systemctl --user`.

## What one real live run found (2026-12-18)

Command:

```sh
research-worker run --topic "free agentic research methods" \
  --topic "local small model distillation" --per-source 3
```

Measured result:

```
SOURCE           OK     REQ  FETCHED  UNIQUE  ERROR / NOTE
bluepages        no       2        0       0  3 free-priced BluePages skills queried via keyless invoke; 0 items; 3 required x402 payment/listing tokens and were skipped without payment
arxiv            yes      2        6       6
openalex         yes      2        6       6
semanticscholar  no       2        0       0  HTTP 429 from https://api.semanticscholar.org/graph/v1/paper/search?...
crossref         yes      2        6       6
pubmed           yes      2        6       6
huggingface      yes      2        5       5
github           yes      2        6       6
wikipedia        yes      2        6       6

items fetched: 41
unique: 41
notes written: 41
dataset rows added: 41 (existing skipped: 0, total rows: 41)
```

- **BluePages** listed 1267 catalog entries (957 priced free, 310 paid) on the verification date. The named research skills include `arxiv-search`, `wikipedia-summary`, `open-library-search`, `github-user-info`, `nasa-apod`, `dictionary-lookup`, `spacex-launches` and `whois-lookup`. All three query-capable skills returned **HTTP 402 x402 payment required** on the keyless invoke route in this run. They were skipped, never paid, and listed in the digest. Direct `/api/v1/invoke/<slug>` also returns a `$5 paid listing` refusal because the catalog truncates listing tokens.
- **Semantic Scholar** returned HTTP 429 on both topics (shared unauthenticated rate limit). Reported as `ok: no` with the real status and error body; the run continued.
- **PubMed** abstracts were fetched with a second free E-utilities call (`efetch` XML) after `esearch` + `esummary`. 37 of 41 rows carry an abstract; 4 rows honestly say the source returned metadata only.
- **No duplicates were fabricated or dropped**: 41 fetched, 41 unique, 41 notes, 41 dataset rows. A second run the same day appends 0 rows.

Planner, same date:

```
research-worker plan --topic "free agentic research methods"
provider: free-council (council)
queries:
  - autonomous agentic workflows for automated literature review
  - design patterns for multi-agent research systems
  - benchmarking agentic reasoning in information retrieval tasks
  - iterative self-correction loops in autonomous research agents
follow-up questions:
  - How do feedback loops improve the accuracy of agent-driven data synthesis?
  - What are the architectural differences between single-agent and multi-agent research frameworks?
  - How can agents mitigate hallucination during long-horizon research tasks?
attempts:
  - ovhcloud / DeepSeek-V4.1-Flash-1017: failed — HTTP 429
  - ovhcloud / gpt-oss-120b: failed — HTTP 429
  - openrouter / google/gemma-4-26b-a4b-it:free: failed — HTTP 429
  - openrouter / google/gemma-4-31b-it:free: failed — HTTP 429
  - free-council / council: ok
```

When every seat is rate-limited the plan falls back to deterministic queries and records each
attempt; it never requires a paid API.

Teach, same date (researcher profile):

```
[ok] packs from-profile      researcher pack rebuilt (44 skills)
[ok] copy dataset            3 copies, 460101 bytes total
[ok] packs install           pack_researcher.jsonl staged
[ok] distill build           { "ok": true, "total_examples": 106, "teacher_file": 106, "hermes_db": 0 }
training attempted: false
next step: Training needs a GGUF + llama.cpp-compatible trainer.
```

`teach` copies the research dataset to `littlebit3/datasets/`, `pack_researcher_research.jsonl`
and the profile's `knowledge/littlebit/`, then runs `littlebit distill build` over the profile
pack plus the research rows. Training itself is never faked: if no GGUF trainer is available the
next step is written to the teach report.

## Free-only by construction

- No payment header (`PAYMENT-SIGNATURE`, `X-Payment-Proof`) is ever sent. BluePages 402 responses become skipped notes.
- Every API request has a 15 s timeout. A failing source is recorded in the per-source report.
- Dataset responses are extractive only: title, metadata and abstract/README snippet from the response. Missing abstracts are marked as not returned, never filled in.
- `OPENROUTER_API_KEY` is read from the environment or Hermes `.env` only when present; it is never printed, stored in a plan or included in errors. GitHub uses `GITHUB_TOKEN` only if already exported.
- `--offline-fixtures DIR` disables the network entirely: fixture lookup first, otherwise an explicit "offline mode: network disabled" error.

## Files and paths

| Path | What |
|---|---|
| `~/.local/share/researcher-loop/library/<date>/digest.md` | Date-stamped cited digest with per-source table and free-method notes |
| `~/.local/share/researcher-loop/library/<date>/items/<source>-<id>.md` | Per-item note with URL, DOI, metadata, extractive summary, citation |
| `~/.local/share/researcher-loop/datasets/researcher-<date>.jsonl` | Instruction/chat JSONL rows for LittleBit |
| `~/.local/share/researcher-loop/plan.json`, `plans/plan-<date>.json` | Latest and dated query plans |
| `~/.local/share/researcher-loop/teach/teach-<date>.json` | Teach report (steps, copies, distill output, training next step) |
| `~/.local/share/littlebit/datasets/researcher-<date>.jsonl` | Combined LittleBit distill output |
| `~/.hermes/profiles/<profile>/scripts/researcher-loop-daily.sh` | Token-free daily script shared by cron and systemd |
| `~/.config/systemd/user/researcher-loop.{service,timer}` | Daily user timer (07:45, 15 min after the Hermes cron job) |

## Stack

| Tool | What it is | How it plugs in |
|---|---|---|
| **researcher-loop-rs** (this repo) | Free research worker + LittleBit dataset pipeline | Writes digests, notes and extractive JSONL |
| **[littlebit-hermes-rs](https://github.com/hunterlaidlawwork/littlebit-hermes-rs)** | Local skill runtime + distill dataset builder | `teach` rebuilds the profile pack, stages rows and runs `distill build` |
| **[free-council-rs](https://github.com/hunterlaidlawwork/free-council-rs)** | Free LLM seat tracker and council | Last planner fallback when keyless OVHcloud / OpenRouter free are rate-limited |
| **[hermes-agent](https://hermes-agent.nousresearch.com/docs)** | Agent runtime with cron | Token-free `--no-agent --script` job on the researcher profile |

## Docs

- [docs/MANUAL.md](docs/MANUAL.md) — every flag, output format, cron/systemd flow, troubleshooting
- [ARCHITECTURE.md](ARCHITECTURE.md) — modules, data flow, invariants
- [CONTRIBUTING.md](CONTRIBUTING.md) — build/test gates, adding a source, refreshing BluePages
- [SECURITY.md](SECURITY.md) — what the worker touches and what it never does
- [CHANGELOG.md](CHANGELOG.md) · [RELEASE_NOTES.md](RELEASE_NOTES.md)

## Tests and gates

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked                       # 32 unit + 5 CLI integration tests, fixtures only
RUSTDOCFLAGS='-D warnings' cargo doc --locked --no-deps --document-private-items
cargo build --release --locked --bin research-worker
sh -n install.sh && sh -n examples/demo.sh
```

## Credits

- **noname** by [@noname-tools/noname](https://github.com/noname-tools/noname) — README presentation and terminal layout inspired by it; not affiliated.
- **ASCII header** — drawn by LO.

## License

MIT. See [LICENSE](LICENSE).
