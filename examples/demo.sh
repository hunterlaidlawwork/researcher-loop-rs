#!/bin/sh
# Offline demo: run the full pipeline against the checked-in fixtures (no network).
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
bin=${RESEARCH_WORKER_BIN:-research-worker}
data=${DEMO_DATA_DIR:-$(mktemp -d)}
trap '[ -n "${DEMO_DATA_DIR:-}" ] || rm -rf "$data"' EXIT
"$bin" --data-dir "$data" run --topic "free agentic research methods" \
  --per-source 3 --offline-fixtures "$here/tests/fixtures" --date 2026-12-18
"$bin" --data-dir "$data" plan --topic "free agentic research methods" \
  --offline-fixtures "$here/tests/fixtures" --date 2026-12-18
