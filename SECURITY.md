# Security

## What research-worker touches

| Asset | Access |
|---|---|
| `~/.local/share/researcher-loop/*` | read/write: library, datasets, plans, teach reports |
| `~/.local/share/littlebit/packs`, `littlebit3/datasets`, `datasets` | write via `littlebit` commands and dataset copies in `teach` |
| `~/.hermes/profiles/<profile>/knowledge/littlebit`, `scripts/`, `cron/jobs.json` | write dataset copy, script; read jobs.json for idempotency |
| `~/.hermes/.env` and profile `.env` files | read-only lookup of `OPENROUTER_API_KEY`; values never printed or stored |
| `~/.config/systemd/user/researcher-loop.{service,timer}` | write systemd user units; enable timer |
| Free HTTPS APIs | GET/POST with 15 s timeout: BluePages `/api/v1/invoke/<slug>`, arXiv, OpenAlex, Semantic Scholar, Crossref, PubMed E-utilities, Hugging Face, GitHub, Wikipedia, OVHcloud keyless chat, OpenRouter free chat |

External commands invoked with fixed argument arrays (no shell): `littlebit`, `hermes`,
`systemctl --user`, `free-council` (optional planner seat). The generated daily script runs
`research-worker run`, `research-worker teach` and `cat` of the digest.

## Never

- **Never pays.** No `PAYMENT-SIGNATURE`, `X-Payment-Proof` or USDC transaction is constructed or
  sent. A BluePages 402 or listing-token refusal is recorded as a skipped paid skill.
- **Never uses a paid API.** Planner seats are keyless OVHcloud, OpenRouter `:free` models (only
  with an existing key) and the optional `free-council` CLI.
- **Never prints keys.** `OPENROUTER_API_KEY` is used only in an `Authorization: Bearer` header
  built in memory; errors are clipped and do not include request headers. `.env` lookup returns the
  value only to the caller.
- **Never fabricates findings.** Summaries are extractive from the source response; missing
  abstracts are explicitly marked. LLM output is used only for search queries in `plan`.
- **Never claims training.** `teach` records `training.attempted: false` and states the next step;
  it does not simulate a model or eval score.
- **Never writes outside the listed paths.** `cron install` refuses to write a script outside the
  profile scripts directory by design (Hermes enforces the same rule).

## Data handling

- Digests, notes and dataset rows contain public titles, abstracts, URLs and metadata from free
  public APIs. Secrets are not present in any of them.
- `teach` bounds the distill input to the profile pack and `pack_researcher_research.jsonl`, and
  passes `--db <hermes>/profiles/<profile>/state.db` so other profiles' conversations are not
  pulled into the researcher dataset.
- Plan files store provider/model/attempts. API keys are never part of a plan.
- Offline mode (`--offline-fixtures`) hard-disables the network layer; tests use only that mode.

## Reporting

Open a private security advisory at
<https://github.com/hunterlaidlawwork/researcher-loop-rs/security/advisories/new> for key handling,
data provenance, cron/systemd or injection issues. Do not paste `.env` contents or keys.
