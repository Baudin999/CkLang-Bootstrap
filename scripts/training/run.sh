#!/usr/bin/env bash
# End-to-end CkLang model pipeline: corpus -> train -> eval -> ollama register.
# Single command. Sequential. Stops at the first failure.
#
# First run is slow (~45-90 min): downloads ~5GB CUDA wheels, ~16GB Gemma 4
# base, builds llama.cpp once, then trains + exports. Subsequent runs are
# much faster (~30 min for retraining + a few min for export).
set -euo pipefail
cd "$(dirname "$0")"

CK_MODEL="${CK_MODEL:-/home/baudin/models/gemma-4-E4B-it-unsloth-bnb-4bit}"
export CK_MODEL

OLLAMA_NAME="${OLLAMA_NAME:-cklang-gemma:dev}"
export OLLAMA_NAME

started=$(date +%s)

step() {
    echo
    echo "============================================================"
    echo "== $1"
    echo "============================================================"
}

step "1/6  Build SFT corpus from corpus apps + .cktest fixtures"
./build-corpus.sh

step "2/6  Build CPT corpus from docs + corpus source"
./build-pretrain.sh

step "3/6  CPT + SFT fine-tune of Gemma 4 E4B"
./train.sh

step "4/6  Evaluate adapter against held-out fixtures"
./eval.sh

step "5/6  Merge + convert to GGUF + register with Ollama"
./export-gguf.sh

step "6/6  Smoke-test the registered model in Ollama"
if command -v ollama >/dev/null 2>&1; then
    ollama run "$OLLAMA_NAME" \
        "Write a CkLang hello-world program. Output only the code."
else
    echo "ollama not on PATH — skipping smoke test." >&2
fi

elapsed=$(( $(date +%s) - started ))
mins=$(( elapsed / 60 ))
secs=$(( elapsed % 60 ))

echo
echo "============================================================"
echo "Pipeline complete in ${mins}m ${secs}s."
echo "Model registered as: $OLLAMA_NAME"
echo "Verify:  ollama list | grep cklang"
echo "Try:     ollama run $OLLAMA_NAME 'Write a CkLang program that ...'"
echo "============================================================"
