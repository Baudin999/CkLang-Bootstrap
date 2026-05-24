#!/usr/bin/env bash
# Walk tests/**/*.cktest and emit corpus.jsonl + corpus.eval.jsonl.
# Pure stdlib — no heavy deps needed.
set -euo pipefail
cd "$(dirname "$0")"
exec uv run python python/build_corpus.py "$@"
