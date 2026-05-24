#!/usr/bin/env bash
# Evaluate the trained adapter against the held-out corpus.eval.jsonl.
set -euo pipefail
cd "$(dirname "$0")"
exec uv run --extra train python python/eval.py "$@"
