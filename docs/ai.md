# AI — the machine-learning corpus and the training loop

Two distinct things share this subject, and neither is a language feature.

1. **The ML corpus** — `Tensor.ck` and the `tensor_*` corpus apps: a capability
   path built *on top of* the locked language, adding no syntax, no keyword and
   no intrinsic.
2. **The training loop** — training a model *about* CkLang. Not built.

There is no SOLL for a language change here, because none is proposed. What
follows is the standing framing and the honest status.

---

## The ML corpus

### The claim being chased

The race is **better knowing** — provable training — not better learning
(loss curves and scale). — `plan_ai.md:3-18`

### The sentinel law

"This weight did not change" is a **bit claim** with a named exit code, never an
epsilon. `SHA256(unlearned) == SHA256(fresh_without_X)` is the shape of the
evidence. — `plan_ai.md:37-40`, `ml-challenges.md:3-16`

### The rules of the path

Pure CkLang. Integer-native: no `/`, no `exp`, no `sqrt`, no float in kernels.
Claims are scoped honestly — proven, measured, argued, or deferred.
— `plan_ai.md:224-239`

Every measurement is CkLang over the floor and adds **zero new intrinsics**:
`Time::now`, memory sampling through raw `openat`/`read_bytes`, results
emission. — `plan_training.md:105-117`

### Explicit non-goals

Scale, throughput parity, GPU lowering, float dynamics, SOTA benchmarks.
— `plan_ai.md:240-244`

### The verification protocol

Ten bit-identical replicas; a 100k-step flat `/proc/self/statm` read taken
through the floor, with no Rust or Python instrumentation; a closed-form
operation count asserted equal to a dynamic counter.
— `plan_training.md:59-103`

The flat-memory reading **corroborates**; it never proves. The proof that the
footprint does not move is the compiler's number, discharged before the run
(CLAUDE.md §1) — "it stayed flat over 100k steps" is the corpus argument the
contract rejects. A run whose statm is flat but whose bound is undischarged is
already a compile error.

The reference model is deliberately hand-derivable: a length-1 weight,
fixed-point `S=16`, integer-only, geometric loss decay reaching exactly 0 by
iteration 6. — `plan_training.md:32-51`

### The ladder

XOR → tic-tac-toe → a micro-LLM capstone → MNIST as the flagship, each
de-risking the next. — `ml-challenges.md:121-133`

---

## The training loop — NOT BUILT

> **Not built.** The bootstrap-era pipeline in `scripts/training/` does plain
> SFT on `.cktest` fixtures only. This document exists so the closed-loop
> direction is planned for from the start rather than retrofitted later.
> — `docs/ai-training.md:153-157`

The direction: reinforcement fine-tuning, RLVF and process supervision, all of
which fit CkLang specifically because the compiler is a verifier, the
diagnostics are structured, the meta substrate is a process signal, and
`.cktest` is already the shape of an oracle. — `docs/ai-training.md:10-58`

Named risks with mitigations: cold start · reward hacking (`mod Empty` compiles
trivially) · compute reality · sample efficiency. — `docs/ai-training.md:60-107`

---

## IST

The corpus apps are the record: `tests/corpus/tensor_*` (compose, bisect,
unlearn, isolate, fed, fedv2, train, ttt, ttt_fed, ttt_unlearn, matvec,
attention, backprop, race, xor) and `tests/corpus/ml_tictactoe`, gated by
`ck_driver/tests/corpus_run.rs` and `ml_tictactoe_run.rs`, and pinned for size
by `ck_driver/tests/sizes_pin.rs`.

`tests/capability/` has no ML cells, and does not need any: nothing here is a
`(law, position)` pair of the language.

---

## Open (owner)

Whether this subject continues at all is an owner call. Nothing in the active
plans depends on it.
