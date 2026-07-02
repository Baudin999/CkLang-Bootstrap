# T7 — Fuzz validator

| | |
|---|---|
| **Phase** | Validators |
| **Status** | 🚫 blocked (type checker blocked on linear types, todo #6; fuzzer grammar extraction deferred) |
| **Depends on** | [T1](T1-tests-eval-and-trap-core.md) |
| **Co-lands with** | the type checker |
| **Front-end prerequisite** | the parser's grammar exposed for input generation; the type checker, so a rejection has a stage to be rejected at |
| **Global slice #** | assigned at landing |

The [third contract validator](validators.md#the-four-and-where-they-land): assertions and mutation tell the compiler about inputs it was *written for*; fuzzing tells it what it does with **garbage**.

## Goal

Generate inputs from the parser's grammar (a property the parser [exposes by construction](../../compiler-level-testing.md#3-fuzz-validator)) and run them through the compiler. The acceptance criterion is two-part:

- **the compiler never panics** — a crash on any input is a defect, full stop;
- **every rejected input carries a valid, coded diagnostic** — a rejection without a stable error code is the bug class fuzzing exists to catch (the compiler *failing* instead of *diagnosing*).

Fuzzing [converges on the meta stream](../../compiler-level-testing.md#3-fuzz-validator) as its validation surface: a healthy run produces a stream full of `Diagnostic`-emitting rejections and zero `PanicRaised` from the compiler itself. This is the test-side reading of the [vision metric](../../compiler-level-testing.md) — *under stress a healthy system fires many asserts (informative) and zero panics (defects)*.

## Gating fixture

A fuzz run over the grammar that produces zero compiler panics and a coded diagnostic for every rejected input — asserted by harvesting the stream: no `PanicRaised` attributable to the compiler, and every error-terminated run carries a `Diagnostic` with a registered code.

## Scope

- **In:** grammar-driven input generation; the no-panic + coded-diagnostic acceptance check; meta-stream harvesting of the fuzz corpus.
- **Out:** mutation ([T6](T6-mutation-validator.md)); boundary-value generation (the [vision fifth generator](../../compiler-level-testing.md)) — its memory-facing half is now [T9](T9-bounded-arena-stress-reconcile.md) (saturating workloads against the arena bounds); a general boundary generator over other value domains remains unsliced.

## Blocked on

- **The type checker** (todo #6, linear types) — a fuzzer needs stages deep enough that rejection is meaningful; a parse-only fuzzer is a thin first step but the full value lands with type-check.
- **Fuzzer grammar extraction** — the parser is meant to expose its grammar, but [the precise shape of that exposure](../../compiler-level-testing.md#whats-not-in-this-document) (CST node schema? a separately-maintained grammar artifact?) is deferred to the parser doc. The fuzzer cannot be built until that exposure is decided.

## Open questions / to refine

- Whether the first fuzz slice is parse-only (startable earlier, against the landed parser) or waits for the type checker; a parse-only fuzzer catches parser panics today and is a candidate to unblock ahead of todo #6.
- Corpus minimization and seed-crash replay — a fuzz failure should reduce to a minimal `.cktest` fixture that reproduces it, feeding the regression corpus.
