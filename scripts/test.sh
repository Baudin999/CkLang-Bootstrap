#!/usr/bin/env bash
# Run the same quality gates the pre-commit hook enforces, so devs can
# verify locally without staging. Mirrors .githooks/pre-commit by design:
# any divergence between this and the hook is a bug.
#
# Corpus mode (`--corpus[:NAME[:FILE]]`) skips the gates and instead runs
# the parser over a corpus subtree, printing per-file diagnostics. See
# `src/rust/crates/ck_parser/tests/corpus.rs` for the harness.

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
RUST_ROOT="$REPO_ROOT/src/rust"

# --- Corpus mode --------------------------------------------------------
#
#   ./scripts/test.sh --corpus                  # every tests/corpus/<dir>
#   ./scripts/test.sh --corpus:types            # one corpus subtree
#   ./scripts/test.sh --corpus:types:Roles.ck   # one file in one corpus
#
# We translate the second `:` to a `/` for the env-var contract
# (`tests/corpus/<NAME>/<FILE>`), then call cargo test on the smoke
# integration test.
if [[ "${1:-}" == --corpus* ]]; then
    raw="${1#--corpus}"
    raw="${raw#:}"                               # strip the leading colon if present
    # Map `NAME:FILE` -> `NAME/FILE`; leave `NAME` and empty alone.
    filter="${raw/:/\/}"
    if [[ -n "${2:-}" ]]; then
        echo "test: --corpus takes its filter inline (--corpus:NAME[:FILE]); got extra arg '$2'" >&2
        exit 2
    fi
    cd "$RUST_ROOT"
    echo "test: corpus smoke (filter='${filter:-*}')"
    CK_CORPUS_FILTER="$filter" cargo test -p ck_parser --test corpus -- \
        --ignored --nocapture corpus_smoke
    exit 0
fi

cd "$RUST_ROOT"

echo "test: cargo fmt --check"
cargo fmt --check

echo "test: cargo clippy --workspace --all-targets -- -D warnings"
cargo clippy --workspace --all-targets --quiet -- -D warnings

echo "test: cargo test --workspace"
cargo test --workspace --quiet
