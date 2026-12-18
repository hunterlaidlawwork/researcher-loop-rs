# Architecture

Single Rust crate (`research-worker` binary + `research_worker` library) with one dependency on
`ureq` (rustls, no native TLS), `clap`, `serde`/`serde_json`, `chrono`, `sha2` and `url`. No web
framework, no async runtime, no database.

## Module map

| Module | Responsibility |
|---|---|
| `src/main.rs` | clap CLI, defaults, exit codes, human/JSON rendering dispatch |
| `src/config.rs` | Embedded topic rotation, source order, 1500-char summary bound, BluePages cache loader (`include_str!` of `docs/bluepages-free-skills.json`) |
| `src/http.rs` | ureq agent with 15 s timeout, fixture lookup, offline network cut-off, honest status errors, `PAYMENT-REQUIRED` capture |
| `src/adapters/mod.rs` | Adapter dispatch, shared clipping/tag stripping/URL encoding, `finish` (clip + stamp) |
| `src/adapters/arxiv.rs` | arXiv Atom feed parser |
| `src/adapters/scholarly.rs` | OpenAlex (inverted abstract rebuild), Semantic Scholar, Crossref (JATS strip, date parts), PubMed (esearch + esummary + efetch XML abstracts) |
| `src/adapters/code.rs` | Hugging Face models + README snippet (with short-query retry), GitHub repo search + raw README snippet |
| `src/adapters/wiki.rs` | Wikipedia MediaWiki search |
| `src/adapters/bluepages.rs` | Free-priced BluePages skill cache, payload mapping, keyless invoke, 402/listing refusal → skipped paid, flexible response parser |
| `src/dedupe.rs` | Canonical URL (lowercase host, strip fragment/tracking/trailing slash), DOI normalization, sha256 short id, `Dedupe` set |
| `src/digest.rs` | `library/<date>/digest.md` + per-item notes |
| `src/dataset.rs` | Extractive response builder, JSONL row with `instruction/context/response` + `messages`, append dedupe by id |
| `src/runner.rs` | Orchestrates topics × sources, global dedupe, per-source stats, writes library + dataset |
| `src/planner.rs` | Prompt, free seats (OVHcloud keyless → OpenRouter free → free-council), JSON extraction, normalization, deterministic fallback, plan persistence |
| `src/teach.rs` | LittleBit pack rebuild, three dataset copies, `packs install`, `distill build`, optional compound, trainer detection + next step, report |
| `src/cron.rs` | Script/unit generation, Hermes cron idempotent install, delivery detection, systemctl apply, verification |
| `src/envfile.rs`, `src/date.rs` | `.env` key lookup without value logging; local YYYY-MM-DD date + day index |

## Data flow (`run`)

```
topics (args / file / rotation)
  └─ for each topic × [bluepages, arxiv, openalex, semanticscholar, crossref,
                       pubmed, huggingface, github, wikipedia]
        adapter(client, query, per_source)
          ├─ offline fixture? ── yes ─▶ parse pure function
          └─ live GET/POST (15 s) ─▶ parse pure function
        └─ SourceOutcome { ok, items, error, skipped_paid, notes }
  └─ global Dedupe.admit(doi|url key)
        ├─ unique items ─┬─▶ digest::write_library ─▶ digest.md + items/*.md
        │                └─▶ dataset::append_rows ─▶ researcher-<date>.jsonl (skip existing ids)
        └─ stats per source ─▶ RunReport (human table or --json)
```

Every adapter parse function is pure (`&str -> Result<Vec<Item>, String>`), so the same code path
runs in tests against fixtures and live against HTTP.

## Invariants

1. **No payment path exists in the code.** `post_json` takes optional headers; BluePages and
   planner pass none or only a free-tier Bearer key. There is no `PAYMENT-SIGNATURE` builder.
2. **Extractive only.** `dataset::extractive_response` concatenates fields from `Item`; nothing
   in the pipeline calls a model to rewrite an abstract. LLM usage is limited to `plan`, which
   produces search queries, not factual summaries.
3. **Offline means offline.** When `Client.offline` is set, `get_text`, `get_json_with_headers`
   and `post_json` return an error before touching the network.
4. **Dedupe is deterministic.** Key is `doi:<normalized>` else `url:<canonical>` else
   `title:<lower>`; id is the first 12 hex chars of sha256(key). Same key → same id → dataset
   append skips it.
5. **Failures are data.** A source error becomes `SourceStat.errors`, a BluePages refusal becomes
   `skipped_paid`, and the run report/digest preserve them.
6. **No fake training.** `teach` runs only external commands and records their real JSON output;
   `training.attempted` is always `false`.

## Planner fallback chain

```
OVHcloud keyless (DeepSeek-V4.1-Flash-1017, gpt-oss-120b)
  └─ OpenRouter free (only if OPENROUTER_API_KEY resolves)
       └─ free-council council --timeout 30 --max-seats 2
            └─ deterministic queries + follow-ups (always succeeds)
```

Each attempt appends `{provider, model, ok, status, error}`. A successful answer must contain a
JSON object with a non-empty `queries` array; it is normalized to 3–5 queries and 2–4 follow-ups
by padding with deterministic entries.

## Teach pipeline

```
datasets/researcher-<date>.jsonl
  ├─ copy → <littlebit>/littlebit3/datasets/researcher-<date>.jsonl
  ├─ copy → <littlebit>/littlebit3/datasets/pack_researcher_research.jsonl
  └─ copy → <hermes>/profiles/<profile>/knowledge/littlebit/researcher-<date>.jsonl

littlebit packs from-profile <profile> --force   → packs/<profile>.json (skills copied)
littlebit packs install <profile>                → littlebit3/datasets/pack_<profile>.jsonl
littlebit distill build --scope parts \
  --packs <profile>,researcher_research \
  --db <profile>/state.db --no-curriculum        → <littlebit>/datasets/researcher-<date>.jsonl
```

`distill build` reads `messages` arrays from both `pack_<profile>.jsonl` (profile skill examples)
and `pack_researcher_research.jsonl` (research rows). `--db` points at the profile's own state.db
so unrelated profiles' history never leaks into the researcher dataset.

## Cron and systemd

- Hermes cron: profile-scoped job `researcher-free-loop`, `--no-agent --script researcher-loop-daily.sh`
  (Hermes resolves scripts relative to `<profile>/scripts/`, so the file must live there).
- systemd user: `researcher-loop.service` runs the same script; `.timer` fires at `--at` + 15 min
  with `Persistent=true`. Both invoke the same script, so behaviour cannot drift.
- Idempotency: jobs.json is read for the job name before creating; systemd files are overwritten
  with identical content and `enable --now` is safe to repeat.

## Tests

- 30+ unit tests inside modules cover parsing (Atom, OpenAlex, S2, Crossref, PubMed two-step and
  abstract XML, HF, GitHub, Wikipedia, BluePages success/refusal), dedupe, dataset rows, digest
  note, plan JSON/fallback, cron schedule/script, topic rotation.
- 5 integration tests in `tests/cli.rs` execute the real binary with `--offline-fixtures` and
  temporary `--data-dir`/`--hermes-home`: full run + second-run dedupe, topic rotation, plan with
  fixture seat and deterministic fallback, teach missing-dataset failure, cron dry-run.
- No test touches the network or the real `~/.hermes`, `~/.local/share` or `~/.config`.
