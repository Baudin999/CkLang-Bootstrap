#!/usr/bin/env bash
# Merge LoRA adapter into the base, export as GGUF, register with Ollama.
# Final result: `ollama list` shows `cklang-gemma:dev` alongside the base.
set -euo pipefail
cd "$(dirname "$0")"

OLLAMA_NAME="${OLLAMA_NAME:-cklang-gemma:dev}"

uv run --extra train python python/export_gguf.py "$@"

MODELFILE="merged/Modelfile"
if [[ ! -f "$MODELFILE" ]]; then
    echo "Modelfile missing at $MODELFILE — export_gguf.py did not complete." >&2
    exit 1
fi

if ! command -v ollama >/dev/null 2>&1; then
    echo "ollama not on PATH — install it, then run: ollama create $OLLAMA_NAME -f $MODELFILE" >&2
    exit 1
fi

echo
echo "Registering $OLLAMA_NAME with Ollama..."
ollama create "$OLLAMA_NAME" -f "$MODELFILE"

echo
echo "Done. Try:  ollama run $OLLAMA_NAME 'Write a CkLang program that ...'"
