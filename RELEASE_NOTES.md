# researcher-loop-rs v0.1.0

First release. `research-worker` is a free research loop for a researcher profile: it queries free
public APIs, writes cited digests and extractive LittleBit datasets, plans with free LLM seats,
teaches the researcher pack, and installs daily Hermes cron + systemd timer automation.

## Highlights

- **Nine free sources**: BluePages free-priced skills, arXiv, OpenAlex, Semantic Scholar,
  Crossref, PubMed (abstracts via efetch XML), Hugging Face (README snippets), GitHub (README
  snippets), Wikipedia. 15 s timeouts, best-effort per source, honest per-source report.
- **No paid APIs, no x402**: BluePages 402/listing refusals are skipped with a note. Planner uses
  keyless OVHcloud, OpenRouter `:free` with an existing key, or `free-council`; deterministic
  fallback always works.
- **Cited + extractive output**: `digest.md`, per-item notes and JSONL rows
  (`instruction`/`context`/`response` + LittleBit `messages`, `source_url`,
  `provenance: extractive`).
- **Teach pipeline**: rebuilds the researcher pack, stages the research rows as
  `pack_researcher_research.jsonl`, copies the dataset to the profile knowledge dir, and runs
  `littlebit distill build`. Training is never faked.
- **Daily automation**: Hermes cron job `researcher-free-loop` (`--no-agent --script`, 07:30) and
  `researcher-loop.timer` (07:45, `Persistent=true`), both running the same token-free script.

## Measured on release day (2026-12-18)

- `run` with two topics at `--per-source 3`: 41 fetched, 41 unique, 41 notes, 41 dataset rows.
  arxiv 6, openalex 6, crossref 6, pubmed 6, github 6, wikipedia 6, huggingface 5,
  semanticscholar 0 (HTTP 429), bluepages 0 (3 skills returned HTTP 402 — skipped, never paid).
- `plan`: keyless OVHcloud and OpenRouter free returned HTTP 429; `free-council` returned 4
  queries and 3 follow-up questions; plan saved.
- `teach`: researcher pack rebuilt (44 skills), 3 dataset copies (460101 bytes), `packs install`
  ok, `distill build` ok with 106 examples (teacher_file 106, hermes_db 0), training not attempted
  (no GGUF trainer), next step recorded.
- Gates: `cargo fmt --check`, `clippy -D warnings`, 32 unit + 5 integration tests, rustdoc
  `-D warnings`, release build, `sh -n install.sh`, `sh -n examples/demo.sh`.

## Install

```sh
git clone https://github.com/hunterlaidlawwork/researcher-loop-rs.git
cd researcher-loop-rs && ./install.sh
```

Linux x86_64, MIT license.
