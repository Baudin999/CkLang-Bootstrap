#!/usr/bin/env bash
# Launch ck_playground — the dev-time inspector for the bootstrap
# compiler. Not the canonical editor (see docs/editor.md). Extra args
# pass through to cargo run, so e.g. `scripts/run.sh --release` works.

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
RUST_ROOT="$REPO_ROOT/src/rust"

cd "$RUST_ROOT"

exec cargo run -p ck_playground "$@"
