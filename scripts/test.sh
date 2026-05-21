#!/usr/bin/env bash
# Run the same quality gates the pre-commit hook enforces, so devs can
# verify locally without staging. Mirrors .githooks/pre-commit by design:
# any divergence between this and the hook is a bug.

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
RUST_ROOT="$REPO_ROOT/src/rust"

cd "$RUST_ROOT"

echo "test: cargo fmt --check"
cargo fmt --check

echo "test: cargo clippy --workspace --all-targets -- -D warnings"
cargo clippy --workspace --all-targets --quiet -- -D warnings

echo "test: cargo test --workspace"
cargo test --workspace --quiet
