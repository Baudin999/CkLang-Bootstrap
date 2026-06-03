#!/usr/bin/env bash
# Gather docs/**/*.md + corpus source into pretrain.jsonl for the CPT phase.
# Pure stdlib — no heavy deps needed.
set -euo pipefail
cd "$(dirname "$0")"
exec uv run python python/build_pretrain.py "$@"
