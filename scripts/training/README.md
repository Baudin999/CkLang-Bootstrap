# CkLang training pipeline

Local QLoRA fine-tune of Gemma 4 E4B (8B, instruction-tuned) on the
`.cktest` corpus in `../../tests/`. Runs end-to-end on a single 4090.

This directory is a **build tool**, not part of CkLang. Nothing in
`src/rust/` or `src/ck/` ever imports from it.

## Run it

```sh
./run.sh
```

That's the whole pipeline: corpus → train → eval → register with Ollama.
First run is slow (~45–90 min: ~5GB CUDA wheels, ~16GB base model,
llama.cpp build, then actual training). Subsequent runs ~30 min.

When the run finishes, the trained model shows up alongside the base:

```sh
ollama list           # cklang-gemma:dev now visible
ollama run cklang-gemma:dev 'Write a CkLang program that ...'
```

## Individual scripts (debugging only)

`run.sh` is just these four chained with `set -euo pipefail`. Run them
individually if you want to inspect a single stage:

```sh
./build-corpus.sh   # walk tests/**/*.cktest → corpus.jsonl + corpus.eval.jsonl
./train.sh          # QLoRA fine-tune → adapters/cklang-e4b/
./eval.sh           # run model against held-out fixtures
./export-gguf.sh    # merge + gguf-convert + ollama create cklang-gemma:dev
```

## First-time setup

`run.sh` calls `uv` which manages Python deps automatically. The first
training run lazily pulls the `train` extra (~5GB of CUDA wheels: torch,
unsloth, peft, trl, bitsandbytes). Nothing to install by hand beyond
`uv` itself.

## Layout

- `python/build_corpus.py` — `.cktest` → JSONL training pairs.
- `python/train.py` — QLoRA fine-tune via Unsloth.
- `python/eval.py` — adapter eval against held-out fixtures.
- `export-gguf.sh` — adapter + base → GGUF → Ollama.
- `pyproject.toml` — uv-managed deps, lockfile in `uv.lock`.

## Base model

`google/gemma-4-E4B-it` — 8B params, 128K context, Apache 2.0,
matching the `gemma4:e4b` GGUF already in your local Ollama.
