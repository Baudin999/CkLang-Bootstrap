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
# Garage mode (`--garage`) runs the SLOW tier: the `primes_actor_garage*`
# drag-race gates (~5 s docker race each), `#[ignore]`d out of the default
# suite by owner decision (2026-07-18, manual-only). Nothing runs them
# automatically; this flag is the only path.
#
# Suite mode (`--NAME[:FILE]`, e.g. `--record` or `--record:missing_brace`)
# skips the gates and runs the `.cktest` conformance harness over just the
# fixtures whose path under `tests/` contains NAME (and FILE), printing each
# matched fixture's diagnostics so you can see exactly what parse errors a
# topic emits. See `src/rust/crates/ck_driver/tests/conformance.rs`.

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

# --- Garage mode --------------------------------------------------------
#
#   ./scripts/test.sh --garage                 # every #[ignore]d garage race
#
# The SLOW tier: the `primes_actor_garage*` drag-race gates (~5 s docker race
# each) are `#[ignore]`d out of the default suite by owner decision
# (2026-07-18, manual-only garage tier — no automatic layer runs them; this
# invocation is the only way the races execute). Runs exactly the ignored
# tests of the garage `*_run` integration tests.
if [[ "${1:-}" == "--garage" ]]; then
    if [[ -n "${2:-}" ]]; then
        echo "test: --garage takes no arguments; got extra arg '$2'" >&2
        exit 2
    fi
    cd "$RUST_ROOT"
    echo "test: garage drag-race tier (#[ignore]d ~5 s races)"
    status=0
    for t in crates/ck_driver/tests/primes_actor_garage*_run.rs; do
        name="$(basename "$t" .rs)"
        cargo test -p ck_driver --test "$name" -- --ignored --nocapture || status=1
    done
    exit "$status"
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

echo "test: cargo test --workspace"
cargo test --workspace --quiet
