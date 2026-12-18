# Contributing

## Ground rules

- Rust only. No Python, Node, Go, C# or shell for logic; shell is limited to `install.sh`,
  `examples/demo.sh` and CI glue around the binary.
- Zero warnings: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and
  `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items` must pass.
- No key values in git, tests, fixtures, screenshots, logs or docs. Tests use fixtures only and
  never touch the network.
- Never add a paid API, an x402 payment step, a `PAYMENT-SIGNATURE` header or a listing purchase.
- Dataset rows stay extractive: title + abstract/README snippet, bounded to 1500 chars, with
  `source_url` and `provenance: extractive`. Never generate facts with a model inside `run`.
- Never delete user files; archive to `attic/` first.

## Build and test

```sh
cargo fmt --all
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
RUSTDOCFLAGS='-D warnings' cargo doc --locked --no-deps --document-private-items
cargo build --release --locked --bin research-worker
sh -n install.sh
sh -n examples/demo.sh
```

Offline demo:

```sh
RESEARCH_WORKER_BIN=target/release/research-worker sh examples/demo.sh
```

## Adding a free source

1. Verify the endpoint is free and keyless (or free-tier with a clearly optional key) with `curl`;
   record the date and an example response in your PR description.
2. Add `src/adapters/<name>.rs` with a pure `parse_*` function returning `Vec<Item>` and a
   `search(query, n, client)` that checks `client.fixture("<name>.json")` first, then calls
   `client.get_text(...)`. Keep the 15 s timeout from `Client`.
3. Register it in `src/adapters/mod.rs` and `src/config.rs::SOURCES`.
4. Add `tests/fixtures/<name>.json` and a unit test for the parser; add it to the expected counts
   in `tests/cli.rs` if it changes the offline fixture run.
5. Update README source table/counts, `docs/MANUAL.md` and `CHANGELOG.md`.

## Refreshing the BluePages cache

```sh
curl -sS https://www.bluepages.ai/api/v1/capabilities?limit=200 -o /tmp/bp.json
# page with nextCursor until hasMore=false, keep skills/capabilities with
# pricing.model == "free" and category == "research" (non pub-* slugs), plus github-user-info
```

Write `docs/bluepages-free-skills.json` with `source`, `captured`, `catalog_total`,
`free_priced`, `paid_priced`, `note` and `skills[]` (`slug`, `name`, `description`, `category`,
`pricing`, `inputs`, `endpoint`, `invoke`, `tags`). Never store full listing tokens; they are not
needed because the worker uses the keyless invoke route and treats refusals as skipped.

## Changing the planner

Keep the fallback order (keyless OVHcloud → OpenRouter free if key → free-council → deterministic)
and keep `max_tokens` small (400). Every attempt must be recorded. Never print or persist the key;
never call a paid model.

## Changing cron/systemd

`--no-agent --script` scripts must live under `<profile>/scripts/` or Hermes refuses them. Keep
the generated script token-free (`research-worker run || exit 1`, `research-worker teach`, print
today's digest). Keep `cron install` idempotent by checking the existing job name before creating.
Regenerate `docs/img/hero.png` if CLI output changes (render real measured output to HTML and
screenshot with headless Chrome).
