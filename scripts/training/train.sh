#!/usr/bin/env bash
# QLoRA fine-tune of Gemma 4 E4B on the CkLang corpus.
# First invocation auto-installs the `train` extra (~5GB: torch, unsloth, etc).
set -euo pipefail
cd "$(dirname "$0")"
exec uv run --extra train python python/train.py "$@"
