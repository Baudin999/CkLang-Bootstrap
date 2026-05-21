#!/usr/bin/env bash
# Activates the project's git hooks by pointing `core.hooksPath` at
# `.githooks/`. Idempotent; safe to re-run.

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
cd "$REPO_ROOT"

git config core.hooksPath .githooks
chmod +x .githooks/pre-commit

echo "Installed hooks. core.hooksPath is now .githooks/"
echo "The pre-commit hook will run rustfmt + clippy::pedantic + cargo test on every commit."
