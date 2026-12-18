---
name: free-research-loop
description: Use when running or extending the daily free research loop; cited digests, LittleBit datasets, cron/timer.
---

# Free Research Loop

`research-worker` runs a free research loop: query free public APIs and BluePages free-priced skills, dedupe by DOI/URL, write a cited markdown digest plus per-item notes, append extractive JSONL rows for LittleBit, and rebuild/stage the researcher pack dataset. It never pays x402 or calls a paid API.

## Commands

```sh
research-worker plan --topic "free agentic research methods"
research-worker run --topic "free agentic research methods" --topic "local small model distillation" --per-source 3
research-worker teach --profile researcher
research-worker cron install --dry-run
research-worker cron install --at 07:30 --profile researcher
```

- `plan` tries free LLM seats in order: keyless OVHcloud, OpenRouter free model when `OPENROUTER_API_KEY` exists, then `free-council council`. Every failure falls back to deterministic queries. Plan saved at `~/.local/share/researcher-loop/plan.json` and `plans/plan-<date>.json`.
- `run` queries BluePages (keyless `/api/v1/invoke/<slug>`, x402/listing refusals skipped with a note), arXiv, OpenAlex, Semantic Scholar, Crossref, PubMed (esearch + esummary + efetch abstracts), Hugging Face, GitHub and Wikipedia with 15s timeouts, best-effort per source.
  - Default topic rotates from the embedded list by day when no `--topic` is given.
  - `--offline-fixtures DIR` reads fixture files and disables network access.
  - Output: `library/<date>/digest.md`, `library/<date>/items/<source>-<id>.md`, and `datasets/researcher-<date>.jsonl` (instruction/context/response + LittleBit `messages`, `source_url`, `provenance: extractive`).
- `teach` rebuilds the LittleBit pack from the profile with `packs from-profile --force`, copies today's dataset into `littlebit3/datasets/`, `pack_researcher_research.jsonl` and the profile's `knowledge/littlebit/`, runs `packs install`, then `distill build --scope parts --packs researcher,researcher_research --db <profile>/state.db --no-curriculum`. Training is never faked; the next step is recorded if no GGUF trainer is available. Optional `--compound <existing-pack>` builds `researcher-compound`.
- `cron install` writes `~/.hermes/profiles/<profile>/scripts/researcher-loop-daily.sh`, creates the token-free Hermes cron job `researcher-free-loop` (`--no-agent --script ...`) when missing, and writes/enables `~/.config/systemd/user/researcher-loop.{service,timer}`. Delivery uses `signal` when the profile lists it, else `local`.

## Rules

- Never send payment headers or list a paid skill. A BluePages 402 / listing-token refusal is a skipped paid skill recorded in the digest.
- Summaries are extractive from title + abstract/README snippets, bounded to 1500 characters. Never add facts the source did not state.
- Report per-source `ok/count/error` honestly; one failing source never aborts the run.
- Audit before relying on a model: `littlebit packs verify`, check dataset provenance and row counts, and never report training that did not run.

## Where things live

- Data: `~/.local/share/researcher-loop/{library,datasets,plans,teach,plan.json}`
- LittleBit: `~/.local/share/littlebit/{packs,datasets,littlebit3/datasets}`
- Source cache: `docs/bluepages-free-skills.json` in the repo
- Tests: `cargo test` (fixtures only, no network)
