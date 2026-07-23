# CkLang training pipeline

Local QLoRA fine-tune of Gemma 4 E4B (8B, instruction-tuned) on the CkLang
sources in `../../tests/`. Runs end-to-end on a single 4090.

The safe 24GB configuration is microbatch `1`, sequence length `1024`, and
gradient accumulation `16`. Training uses Unsloth checkpointing, CPU
activation offloading, and releases the CPT optimizer before SFT. Sequence
length is still important; gradient accumulation changes the effective batch,
not peak VRAM.

Two sources, teaching opposite things, are kept strictly apart:

- `tests/corpus/**` — real, complete, **valid** apps in the full intended
  language. The source for *writing* CkLang (`code-gen` whole-file examples
  and `impl-from-header` `.ckh`→`.ck` pairs). Never fragments.
- `tests/**/*.cktest` — conformance fixtures: tiny, mostly **deliberately
  invalid** snippets, each paired with the diagnostics the compiler must emit.
  The source for *diagnosing* CkLang (`diagnostics` examples; `(none)` kept as
  a negative example) — never for writing it.

Conflating them was the original bug: the builder walked `.cktest` only,
emitted a code-gen pair from every fixture (the malformed ones included), and
never read the corpus — so the model learned broken fragments as canonical and
never saw a real program.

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

`run.sh` is just these chained with `set -euo pipefail`. Run them
individually if you want to inspect a single stage:

```sh
./build-corpus.sh    # corpus apps + .cktest fixtures → corpus.jsonl + corpus.eval.jsonl
./build-pretrain.sh  # docs + corpus source → pretrain.jsonl (raw CPT text)
./train.sh           # CPT (raw text) then SFT (instruction pairs) → adapters/cklang-e4b/
./eval.sh            # run model against held-out fixtures
./export-gguf.sh     # merge + gguf-convert + ollama create cklang-gemma:dev
```

For a 24GB GPU, the explicit equivalent is:

```sh
./train.sh --batch-size 1 --grad-accum 16 --max-seq-length 1024
```

`train.sh` runs two phases on one LoRA adapter: a **CPT** pass over
`pretrain.jsonl` (raw next-token on the docs + corpus source — this is what
teaches the *language*), then the **SFT** pass over `corpus.jsonl` (what shapes
the *assistant*). The CPT phase is skipped if `pretrain.jsonl` is absent, so
`./build-pretrain.sh` is a prerequisite for it; pass `--skip-pretrain` to
`train.py` to force SFT-only.

## First-time setup

`run.sh` calls `uv` which manages Python deps automatically. The first
training run lazily pulls the `train` extra (~5GB of CUDA wheels: torch,
unsloth, peft, trl, bitsandbytes). Nothing to install by hand beyond
`uv` itself.

## Layout

- `python/build_corpus.py` — corpus apps + `.cktest` fixtures → SFT JSONL pairs.
- `python/build_pretrain.py` — docs + corpus source → raw-text CPT JSONL.
- `python/train.py` — CPT then SFT QLoRA fine-tune via Unsloth.
- `python/eval.py` — adapter eval against held-out fixtures, including `ckc check`
  validation of generated code.
- `export-gguf.sh` — adapter + base → GGUF → Ollama.
- `pyproject.toml` — uv-managed deps, lockfile in `uv.lock`.

## Base model

`google/gemma-4-E4B-it` — 8B params, 128K context, Apache 2.0,
matching the `gemma4:e4b` GGUF already in your local Ollama.

## Compiler-backed evaluation

Evaluation uses the workspace compiler at
`src/rust/target/debug/ckc` (or `ckc` on `PATH`) as an oracle for
`code-gen` and `impl-from-header` outputs. It preserves the raw model output,
extracts fenced code for checking, and writes `compiled`, exit code, and exact
compiler output to `eval_results/predictions.jsonl`.

Build the compiler before evaluation when needed:

```sh
cargo build -p ckc --manifest-path ../../src/rust/Cargo.toml
./eval.sh --stdlib ../../tests/corpus/stdlib
```

Use `--no-compile` only for a model smoke test. A non-empty generation is not
considered a successful code generation result unless the compiler accepts it.
