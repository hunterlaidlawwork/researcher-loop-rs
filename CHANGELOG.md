# Changelog

All notable changes to this project are documented here. Format follows Keep a Changelog; the
project uses semantic versioning.

## [0.1.0] — 2026-12-18

### Added

- `research-worker run`: topics from `--topic`, `--topics-file` or embedded daily rotation; nine
  free adapters (BluePages free-priced skills, arXiv, OpenAlex, Semantic Scholar, Crossref,
  PubMed with abstracts, Hugging Face, GitHub, Wikipedia); 15 s timeouts; per-source honest
  `ok/requests/fetched/unique/error` report; global DOI/URL dedupe with sha256 short ids.
- Markdown output: `library/<date>/digest.md` and per-item notes with citations, 1500-char
  extractive summaries and provenance lines.
- Dataset output: `datasets/researcher-<date>.jsonl` with `instruction`, `context`, `response`,
  `source_url`, `provenance: extractive`, plus ChatML `messages` for LittleBit distill/reflex;
  append dedupe by id.
- BluePages cache `docs/bluepages-free-skills.json` (catalog snapshot: 1267 entries, 957 free
  priced, 310 paid; 8 named research/developer skills) and keyless invoke client that skips HTTP
  402 x402 and listing-token refusals without paying.
- `research-worker plan`: free planner trying keyless OVHcloud, OpenRouter `:free` when a key
  exists, and `free-council`; deterministic fallback; saves `plan.json` and dated plans.
- `research-worker teach`: rebuilds the profile LittleBit pack, copies today's dataset to three
  destinations, stages and runs `littlebit distill build` with the profile's own state.db,
  optional `--compound`, trainer detection with honest next step.
- `research-worker cron install`: token-free Hermes `--no-agent --script` job
  `researcher-free-loop`, idempotent creation, delivery detection (`signal` else `local`),
  systemd user service + timer (`Persistent=true`, +15 min), apply and verification.
- `install.sh` with prebuilt fallback and checksum check; skill `free-research-loop`; README with
  real measured run, hero screenshot, architecture, manual, contributing, security, changelog,
  release notes, CI/audit/release workflows, deny/rustfmt/clippy config, fixtures and tests.
- 32 unit tests + 5 CLI integration tests, all offline; `--offline-fixtures` disables network.

### Notes

- Semantic Scholar's unauthenticated endpoint returned HTTP 429 during the recorded live run; it
  is reported per source and never blocks other adapters.
- On the recorded date all three query-capable BluePages free-priced skills returned HTTP 402 on
  the keyless invoke route; they are skipped and listed in the digest.
