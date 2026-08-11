# CkLang training pipeline

Local QLoRA fine-tune of Gemma 4 E4B (8B, instruction-tuned) on the CkLang
sources in `../../tests/`. Runs end-to-end on a single 4090.

The safe 24GB configuration is microbatch `1`, sequence length `1024`, and
gradient accumulation `16`. Training uses Unsloth checkpointing, CPU
activation offloading, and releases the CPT optimizer before SFT. Sequence
length is still important; gradient accumulation changes the effective batch,
not peak VRAM.

## What the model is trained on

Four kinds of example, from three generators. The first two kinds come from
whole files; the last two come from *deleting lines* out of files that compile,
which is both the larger source and the closer match to how the model is
actually used.

| kind | prompt | answer | count |
|---|---|---|---|
| `code-gen` | write file X of app Y | the whole file | 235 |
| `impl-from-header` | here is `X.ckh` | the matching `X.ck` | 8 |
| `diagnostics` | here is some CkLang | the diagnostics `ckc` emits | 302 |
| `infill` | a windowed file with a `<<<FILL>>>` hole | the missing lines | 1406 |
| `repair` | a broken section **+ the real compiler errors** | the corrected section | 998 |

`infill` and `repair` are two readings of one mutation: delete a few lines from
an app that checks clean, ask `ckc` what happened, and emit both the "finish
this" pair and — when the hole actually broke the build — the "fix this" pair
carrying the diagnostics the compiler really produced. Nothing about the error
text is synthesized. 71% of holes break the build; the rest are still valid
infill training, tagged `breaks_build: false`.

Prompts are a **window** around the hole, not the whole file — see the
sequence-length section below for why that matters more than it sounds.

## Two sources, kept apart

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
./build-infill.sh    # line-deletion mutations → infill.jsonl + infill.eval.jsonl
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

- `python/oracle.py` — the compiler oracle; the one place that runs `ckc`.
- `python/build_corpus.py` — corpus apps + `.cktest` fixtures → SFT JSONL pairs.
- `python/build_infill.py` — line-deletion mutations → infill + repair pairs.
- `python/build_pretrain.py` — docs + corpus source → raw-text CPT JSONL.
- `python/train.py` — CPT then SFT QLoRA fine-tune via Unsloth.
- `python/eval.py` — adapter eval against held-out fixtures, including `ckc check`
  validation of generated code.
- `export-gguf.sh` — adapter + base → GGUF → Ollama.
- `pyproject.toml` — uv-managed deps, lockfile in `uv.lock`.

## Sequence length and the eval-time OOM

Two failures with one root, both fixed; both worth understanding before
changing `max_seq_length` or the model.

**Truncation was destroying 62% of the data.** `max_seq_length` was 1024 while
examples embedded whole corpus files — up to 17,689 tokens. Truncation cuts from
the *right*, which is where the assistant's answer lives, so those examples
degraded to "prompt, no answer". Nothing errors; the loss curve looks fine.
The fix is windowing (`build_infill.py --context-lines`, default 16, with a
tighter window again for `repair`) plus a whole-file size cap in
`build_corpus.py`. Measured against the real Gemma tokenizer:

| | over 1024 | over 2048 | max |
|---|---|---|---|
| before | 62% | 5.4% | 17,689 |
| after | 15% | **0%** | **1,985** |

`build_infill.py` prints the length distribution and a suggested
`--max-seq-length` on every run, so the value is a measurement rather than a
habit. It is now **2048**.

**The OOM "deep into training" was the eval.** Gemma's vocabulary is 262,144
tokens, so one 2048-token sequence's logits are 1.07 GB in bf16 and 2.15 GB
upcast to fp32 for the loss. `eval_strategy="epoch"` with no `compute_metrics`
still made the Trainer gather and concatenate every eval batch's logits — then
discard them. That allocation lands at the *first epoch boundary*, which is why
it never failed at step 0. `prediction_loss_only=True` fixes it; loss is the
only eval number this run consumes.

If you switch base models, re-measure: a smaller vocabulary is a large VRAM
saving at the same sequence length, and it scales with `max_seq_length`.

## Base model

`google/gemma-4-E4B-it` — 8B params, 128K context, Apache 2.0,
matching the `gemma4:e4b` GGUF already in your local Ollama.

## Compiler-backed evaluation

`python/oracle.py` is the single place that asks `ckc` whether something is
valid CkLang. The builder, the infill generator and the eval all go through it.

It checks a **project directory**, never a lone file — that distinction is the
whole ballgame:

```sh
ckc check tests/corpus/freestanding_mem/Main.ck --stdlib …   # exit 1: "cannot find module or effect `Floor`"
ckc check tests/corpus/freestanding_mem        --stdlib …   # exit 0: clean
```

`ckc check <file.ck>` resolves that module in isolation, so every cross-module
reference is an undeclared name and `--stdlib` is accepted and then ignored.
The oracle used to do exactly that, which meant every generation that touched
the stdlib scored `compiled: false` and the reported compile rate measured
roughly "did the model avoid using the language". A generation is now scored by
copying the real app it belongs to, overwriting the one file the prompt asked
for, and checking the directory.

Two consequences worth knowing:

- **Scores are baseline-relative.** 7 of 118 corpus apps (the `*_trapped` ones
  and `types`) carry a `trap.md` declaring a known front-end gap and do not
  check clean. Exit 0 is unreachable there no matter what the model writes, so
  those are excluded from the headline rate rather than charged to the model.
- **The verifier is verified on every run.** A broken oracle fails quietly — it
  reports 0%, which looks exactly like a bad model. So before trusting a number,
  `eval.py` asserts that the oracle accepts a reference answer and rejects a
  corrupted one. Run it alone, no GPU required:

  ```sh
  python3 python/eval.py --self-test
  ```

Build the compiler before evaluation when needed (release is preferred
automatically — ~20 ms per check against ~91 ms in debug):

```sh
cargo build --release -p ckc --manifest-path ../../src/rust/Cargo.toml
./eval.sh
```

`--stdlib` now defaults to `tests/corpus/stdlib`; the oracle is meaningless
without it, so it is no longer opt-in. Use `--no-compile` only for a model
smoke test.
