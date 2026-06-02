#!/usr/bin/env bash
# Run the same quality gates the pre-commit hook enforces, so devs can
# verify locally without staging. Mirrors .githooks/pre-commit by design:
# any divergence between this and the hook is a bug.
#
# Corpus mode (`--corpus[:NAME[:FILE]]`) skips the gates and instead runs the
# role-aware corpus harness in inspect mode over a corpus subtree, printing
# per-file diagnostics (full front-end: parse + resolve). See
# `src/rust/crates/ck_driver/tests/corpus.rs` (`corpus_inspect`) for the harness.
#
# Suite mode (`--NAME[:FILE]`, e.g. `--record` or `--record:missing_brace`)
# skips the gates and runs the `.cktest` conformance harness over just the
# fixtures whose path under `tests/` contains NAME (and FILE), printing each
# matched fixture's diagnostics so you can see exactly what parse errors a
# topic emits. See `src/rust/crates/ck_driver/tests/conformance.rs`.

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
# (`tests/corpus/<NAME>/<FILE>`), then call cargo test on the inspect-mode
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
    echo "test: corpus inspect (filter='${filter:-*}')"
    CK_CORPUS_FILTER="$filter" cargo test -p ck_driver --test corpus -- \
        --ignored --nocapture corpus_inspect
    exit 0
fi

# --- Suite mode ---------------------------------------------------------
#
#   ./scripts/test.sh --record                 # every tests/parser/record fixture
#   ./scripts/test.sh --record:missing_brace   # one fixture by name
#   ./scripts/test.sh --lex                    # works for any tests/ subtree
#
# Any `--NAME[:FILE]` that is not `--corpus` selects `.cktest` fixtures whose
# path under `tests/` contains the filter (the `:` becomes a `/`, matching the
# `tests/<...>/<NAME>/<FILE>` layout), runs the conformance harness over just
# those, and prints each matched fixture's diagnostics.
if [[ "${1:-}" == --* ]]; then
    raw="${1#--}"
    filter="${raw/:/\/}"                         # NAME:FILE -> NAME/FILE
    if [[ -n "${2:-}" ]]; then
        echo "test: --$raw takes its filter inline (--NAME[:FILE]); got extra arg '$2'" >&2
        exit 2
    fi
    cd "$RUST_ROOT"
    echo "test: cktest fixtures (filter='${filter}')"
    CK_CKTEST_FILTER="$filter" cargo test -p ck_driver --test conformance -- --nocapture
    exit 0
fi

cd "$RUST_ROOT"

echo "test: cargo fmt --check"
cargo fmt --check

echo "test: cargo clippy --workspace --all-targets -- -D warnings"
cargo clippy --workspace --all-targets --quiet -- -D warnings

echo "test: cargo test --workspace"
cargo test --workspace --quiet
