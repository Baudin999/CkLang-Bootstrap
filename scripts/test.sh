#!/usr/bin/env bash
# The local quality-gate entrypoint. CLAUDE.md §7: NO CI, no git hooks —
# this script, run via test-rotate.sh, IS the gate. (The former
# .githooks/pre-commit was never installed, diverged, and was deleted
# 2026-08-15.)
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
#

# Direct invocation is refused: this machine has a degraded P-core (see
# cpu_broken.md) and the gate must run through test-rotate.sh, which offlines
# nothing but pins the run to a rotating CPU subset and refuses if the bad
# core is back online. test-rotate.sh sets the marker below when it is the
# caller; nothing else may set it.
if [[ "${CK_VIA_TEST_ROTATE:-}" != "1" ]]; then
    echo "use test-rotate.sh to spare my CPU, we already have broken P-cores." >&2
    exit 1
fi

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
RUST_ROOT="$REPO_ROOT/src/rust"

# Every mode below shells out to cargo, so the compiler is checked once, here,
# before any of them. `rust-toolchain.toml`'s pin is silently overridable by a
# `RUSTUP_TOOLCHAIN` in the environment; see the guard for why that matters.
# shellcheck source=lib/toolchain-guard.sh
source "$REPO_ROOT/scripts/lib/toolchain-guard.sh"
assert_pinned_toolchain "$RUST_ROOT"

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

# Build `ckc` once, here, and tell the harness it need not build it again.
# Fourteen integration targets drive `ckc` as a child process, and each one
# otherwise spawns its own nested `cargo build -p ckc` to guarantee the binary
# exists. Those are no-op fingerprint checks, but each still starts cargo, reads
# the workspace, and waits on the target-dir lock — fourteen times, serially,
# for a binary this line has already produced. A bare `cargo test` still builds
# it per target; the skip is only ever an assertion the caller has earned.
echo "test: cargo build -p ckc (once, for the run gates)"
cargo build -p ckc --quiet
export CK_TEST_CKC_PREBUILT=1

# `--no-fail-fast` is a CORRECTNESS requirement of this gate, not a speed knob.
# Without it, cargo stops at the first failing test binary and every target
# after it silently never runs — so ONE stale red hides an unbounded number of
# others, and the gate reports "1 failure" when the truth is four. That is
# exactly how it went unnoticed that `ck_docs_linkchecker` (a split casualty,
# since deleted) was masking two live architectural-rule violations and a
# second dead-path test. A gate whose output depends on which red comes first
# is not a gate. Run everything, report everything.
echo "test: cargo test --workspace --no-fail-fast"
cargo test --workspace --quiet --no-fail-fast
