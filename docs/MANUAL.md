# research-worker manual

Version 0.1.0. Every flag, output file and automation step. The [README](../README.md) has the
measured evidence and quick start.

**Contents**

1. [Commands](#1-commands)
2. [run](#2-run)
3. [plan](#3-plan)
4. [teach](#4-teach)
5. [cron install](#5-cron-install)
6. [Dataset and note formats](#6-dataset-and-note-formats)
7. [BluePages free-priced skills](#7-bluepages-free-priced-skills)
8. [Offline fixtures](#8-offline-fixtures)
9. [Files and paths](#9-files-and-paths)
10. [Troubleshooting](#10-troubleshooting)

---

## 1. Commands

Global options, accepted before or after the subcommand:

| Option | Default | What |
|---|---|---|
| `--data-dir DIR` | `$RESEARCH_WORKER_DATA_DIR` else `~/.local/share/researcher-loop` | Research output root |
| `--hermes-home DIR` | `~/.hermes` | Hermes home used for `.env` key lookup and profiles |

```sh
research-worker run [OPTIONS]
research-worker plan [OPTIONS]
research-worker teach [OPTIONS]
research-worker cron install [OPTIONS]
research-worker --help
```

Exit codes: `0` success, `1` run found no items / teach step failed / cron install incomplete,
`2` invalid arguments.

## 2. run

```sh
research-worker run [--topic "..."]... [--topics-file FILE] [--per-source N] \
  [--offline-fixtures DIR] [--json] [--date YYYY-MM-DD]
```

- `--topic` repeatable. If neither `--topic` nor `--topics-file` is given, today's topic is picked from the embedded rotation by day index: *agentic research for free*, *free science and research APIs and BluePages skills*, *local small-model distillation and compounding*, *useful GitHub repos for building agents and Hermes*, *free LLM providers and model APIs*, *Rust egui ratatui tooling*.
- `--topics-file` accepts one topic per line; blank lines and `#` comments are skipped. Topics from `--topic` come first, then file entries.
- `--per-source N` default 5 (examples use 3). Must be ≥ 1.
- `--offline-fixtures DIR` reads fixture files by name and disables network access.
- `--json` prints the machine-readable `RunReport`.

Per run: every source adapter is called for every topic with a 15 s HTTP timeout; errors are
recorded per source and never abort the run. Items are deduped globally by DOI (preferred) or
canonical URL. Output:

- `library/<date>/digest.md`
- `library/<date>/items/<source>-<id>.md`
- `datasets/researcher-<date>.jsonl` (rows deduped by `id` against the existing file)

Printed totals: items fetched, unique, notes written, dataset rows added, rows skipped as
existing, total rows in the dataset, plus the per-source `ok/requests/fetched/unique/error`
table and the list of skipped BluePages paid skills.

## 3. plan

```sh
research-worker plan [--topic "..."] [--date YYYY-MM-DD] [--offline-fixtures DIR] \
  [--profile researcher] [--json]
```

Expands one topic (default: today's rotated topic) into 3–5 search queries and 2–4 follow-up
questions using free seats only, tried in this order:

1. **Keyless OVHcloud AI Endpoints** — `POST https://oai.endpoints.kepler.ai.cloud.ovh.net/v1/chat/completions`, models `DeepSeek-V4.1-Flash-1017`, then `gpt-oss-120b`, `max_tokens: 400`, no key.
2. **OpenRouter free** — only when `OPENROUTER_API_KEY` exists in the environment or Hermes `.env` (`~/.hermes/.env`, `profiles/default/.env`, `profiles/<profile>/.env`). Models `google/gemma-4-26b-a4b-it:free`, then `google/gemma-4-31b-it:free`. The key is sent as a Bearer header and never logged.
3. **free-council CLI** — `free-council council "<prompt>" --timeout 30 --max-seats 2` when the binary is on `PATH` (override with `RESEARCH_WORKER_FREE_COUNCIL`).

If all seats fail or return unusable JSON, the planner writes deterministic queries and records
the failure list in `attempts` and `fallback_reason`. Every attempt — provider, model, status,
error — is stored in the plan. Output: `plans/plan-<date>.json` and `plan.json` (latest) in the
data dir.

## 4. teach

```sh
research-worker teach [--profile researcher] [--date YYYY-MM-DD] \
  [--littlebit-root DIR] [--compound EXISTING_PACK] [--json]
```

Steps, each recorded in `teach/teach-<date>.json`:

1. `littlebit --root <root> packs from-profile <profile> --profile-home <hermes>/profiles --force`
2. Copy today's dataset to:
   - `<root>/littlebit3/datasets/researcher-<date>.jsonl`
   - `<root>/littlebit3/datasets/pack_researcher_research.jsonl` (the file `distill build` reads as a teacher file)
   - `<hermes>/profiles/<profile>/knowledge/littlebit/researcher-<date>.jsonl`
3. `littlebit --root <root> packs install <profile>` — stages `pack_<profile>.jsonl`.
4. `littlebit --root <root> distill build --out <root>/datasets/researcher-<date>.jsonl --db <hermes>/profiles/<profile>/state.db --scope parts --packs <profile>,researcher_research --no-curriculum`
5. Optional: `--compound EXISTING_PACK` runs `littlebit --root <root> compound build --name researcher-compound --packs <profile>,EXISTING_PACK --force`.
6. Trainer check: looks for `llama-server`, `llama-finetune` on `PATH` or in `~/apps/llama.cpp`, `~/apps/llama-cuda`, `~/.local/bin`, and counts `.gguf` files in `<root>/models` and `~/models`. **It never runs training.** `training.attempted` is always `false`; `training.next_step` states what is still needed.

`teach` exits `1` when the dataset for the date is missing (run `research-worker run` first) or a
required step fails. Training needs a GGUF + llama.cpp-compatible trainer; the dataset is the
artifact this tool produces.

## 5. cron install

```sh
research-worker cron install [--at 07:30] [--profile researcher] [--profile-home DIR] \
  [--config-home DIR] [--deliver TARGET] [--binary PATH] [--dry-run] [--json]
```

Writes and applies:

- `~/.hermes/profiles/<profile>/scripts/researcher-loop-daily.sh` (mode 0755): runs
  `research-worker run || exit 1`, then `research-worker teach`, then prints today's digest.
  The script path is derived from the profile home (`<profile-home>/<profile>/scripts/`) because
  Hermes cron resolves `--script` relative to that directory.
- Hermes cron job `researcher-free-loop` on the profile, schedule `M H * * *`:
  `hermes -p <profile> cron create '<schedule>' --name researcher-free-loop --no-agent --script researcher-loop-daily.sh --deliver <target>`.
  Hermes supports `--no-agent --script`, so the job is token-free: stdout is delivered verbatim.
  Idempotent: if `cron/jobs.json` already contains the job name, creation is skipped.
  Delivery target: `--deliver` override; otherwise `signal` when `hermes -p <profile> send --list`
  lists Signal, else `local`.
- `~/.config/systemd/user/researcher-loop.service` (oneshot, runs the daily script) and
  `researcher-loop.timer` (`OnCalendar=*-*-* HH:MM:00`, `Persistent=true`, 15 minutes after the
  Hermes cron time to avoid a double run). Then `systemctl --user daemon-reload` and
  `systemctl --user enable --now researcher-loop.timer`.

`--dry-run` prints the script, units and commands without writing or calling anything. The
report includes verified `hermes -p <profile> cron list` output and timer state.

## 6. Dataset and note formats

Dataset row (`datasets/researcher-<date>.jsonl`, one object per line):

```json
{
  "id": "695ecc8d1240",
  "instruction": "Summarize this arxiv result for the research topic \"...\". Use only the text given; do not add facts.",
  "context": "Research topic: ...\nResult source: arxiv\nTitle: ...\nURL: ...",
  "response": "Title: ...\nSource: arxiv\nURL: ...\nDOI: ...\nPublished: ...\nMetadata: ...\nAbstract: ...",
  "source_url": "https://...",
  "source": "arxiv",
  "doi": "10.xxxx/...",
  "topic": "...",
  "date": "YYYY-MM-DD",
  "provenance": "extractive",
  "dedupe_key": "doi:...",
  "messages": [
    {"role": "system", "content": "You are a research assistant. Reproduce only what the source text says. Never invent facts. If the abstract is missing, say it was not returned."},
    {"role": "user", "content": "instruction + context"},
    {"role": "assistant", "content": "response"}
  ]
}
```

`messages` and `source` are the fields LittleBit's `distill build` reads from `pack_*.jsonl`
teacher files; `instruction/context/response` and `source_url` are there for reflex teaching and
provenance checks. Responses are strictly extractive; when a source returns no abstract the
response says so.

Item note (`library/<date>/items/<source>-<id>.md`) contains title, source, topic, URL, DOI,
published date, metadata, retrieval date, the extractive summary (≤1500 chars) and a citation
line. The digest repeats the source table and groups items by topic.

## 7. BluePages free-priced skills

- Catalog: `GET https://www.bluepages.ai/api/v1/capabilities` (also aliased by `/api/v1/skills`). The repo snapshot lives in `docs/bluepages-free-skills.json` and is embedded with `include_str!`.
- Free-priced skills are those with `pricing.model == "free"` / `price == 0`. On the snapshot date the catalog had 1267 entries: 957 priced free, 310 paid. Named research-category skills: `wikipedia-summary`, `dictionary-lookup`, `nasa-apod`, `open-library-search`, `spacex-launches`, `arxiv-search`, `whois-lookup`, plus development-category `github-user-info`.
- The worker attempts only skills whose inputs map to a topic: `arxiv-search` (`query`), `wikipedia-summary` (`title`), `open-library-search` (`q`). Each is invoked at `POST https://www.bluepages.ai/api/v1/invoke/<slug>` with **no payment headers**.
- A `402`, a `PAYMENT-REQUIRED` header, or a JSON refusal mentioning listing/payment/paid is recorded in `skipped_paid` and shown in the digest. The tool never retries with payment and never buys a $5 listing.
- To refresh the cache: fetch the catalog JSON, filter `category == "research"` and non-`pub-*` slugs (plus `github-user-info`), and rewrite `docs/bluepages-free-skills.json` with the same shape and the capture date.

## 8. Offline fixtures

`--offline-fixtures DIR` disables all network access. Fixture names:

| File | Used by |
|---|---|
| `arxiv.xml` | arXiv Atom feed |
| `openalex.json` | OpenAlex works |
| `semanticscholar.json` | Semantic Scholar Graph |
| `crossref.json` | Crossref works |
| `pubmed_search.json`, `pubmed_summary.json`, `pubmed_fetch.xml` | PubMed (abstract XML optional) |
| `huggingface.json`, `huggingface_readme.md` | Hugging Face |
| `github.json`, `github_readme.md` | GitHub |
| `wikipedia.json` | Wikipedia |
| `bluepages_<slug>.json` or `bluepages_invoke.json` | BluePages skills |
| `planner_ovh.json` or `planner.json` | Planner chat-completion response |

Missing fixtures produce explicit `offline mode: network disabled; missing fixture` errors; they
never fall through to the network. `tests/fixtures/` has a complete set.

## 9. Files and paths

| Path | Purpose |
|---|---|
| `<data>/library/<date>/digest.md` | Dated digest |
| `<data>/library/<date>/items/*.md` | Per-item notes |
| `<data>/datasets/researcher-<date>.jsonl` | Extractive dataset rows |
| `<data>/plans/plan-<date>.json`, `<data>/plan.json` | Plans |
| `<data>/teach/teach-<date>.json` | Teach report |
| `<littlebit>/packs/<profile>.json` | Rebuilt LittleBit pack |
| `<littlebit>/littlebit3/datasets/researcher-<date>.jsonl` | Copied dataset |
| `<littlebit>/littlebit3/datasets/pack_researcher_research.jsonl` | Teacher file for distill |
| `<littlebit>/datasets/researcher-<date>.jsonl` | Distill output |
| `<hermes>/profiles/<profile>/knowledge/littlebit/researcher-<date>.jsonl` | Profile knowledge copy |
| `<hermes>/profiles/<profile>/scripts/researcher-loop-daily.sh` | Cron/timer script |
| `~/.config/systemd/user/researcher-loop.{service,timer}` | systemd user units |

## 10. Troubleshooting

- **`bluepages: ok no, 0 items`** — normal when free-priced skills require x402/listing tokens. The digest lists each skipped skill; no payment is attempted.
- **`semanticscholar: HTTP 429`** — shared unauthenticated rate limit. Wait and run again; other sources still complete.
- **`huggingface: 0 items`** — the HF search API requires every term to match. The adapter retries with shorter keyword subsets (e.g. `distillation`); if all return empty it reports 0 with `ok: yes`.
- **`plan: provider deterministic`** — all free seats failed (often HTTP 429 on shared keyless tiers). The attempts list says why; re-run later for an LLM-expanded plan.
- **`teach: dataset not found`** — run `research-worker run` for the same date first, or pass `--date`.
- **`teach: packs from-profile failed`** — `littlebit` not on `PATH`; use `--littlebit-root` and install `littlebit-hermes-rs`.
- **`cron: deliver local`** — the researcher profile has no messaging channel; output stays in `~/.hermes/profiles/researcher/cron/output/`. Start the profile gateway or pass `--deliver signal` after configuring Signal.
- **systemd timer inactive** — run `systemctl --user daemon-reload && systemctl --user enable --now researcher-loop.timer`; check `systemctl --user status researcher-loop.timer`.
- **Cron script path outside scripts dir** — the script must live in `<profile>/scripts/`; `cron install` writes it there. Do not pass an absolute path outside that directory.
