# T8 — Determinism / replay

| | |
|---|---|
| **Phase** | The floor — the strongest check |
| **Status** | 🚫 blocked (R12 on standard-effect recording, todo #7; M7 + the as-if optimizer co-design) |
| **Depends on** | [T5](T5-runtime-and-memory-inspection.md) (the inspection surface) |
| **Co-lands with** | [R12 — deterministic replay](../runtime/R12-deterministic-replay.md) + [M7 — determinism & observability](../memory-model/M7-determinism-observability.md) |
| **Runtime/memory prerequisite** | scheduler-decision recording (R12); replay-stable arenas (M7) |
| **Global slice #** | assigned at landing |

The deepest runtime invariant a test can assert: a run is **reproducible**. This is the strongest check the harness offers and the acceptance test for the [as-if optimizer](../runtime/R10-as-if-optimizer.md).

## Goal

A recorded concurrent test **replays to a byte-identical meta stream**, and the runner asserts a [meta-stream diff of zero](runtime-inspection.md#determinism-as-a-testable-property). Two pieces make it possible, and both are co-designed here:

- **[Deterministic allocation](../memory-model/determinism-and-observability.md#deterministic-allocation)** ([M7](../memory-model/M7-determinism-observability.md)) — `(arena-id, offset)` handles instead of raw pointers make an actor's arena byte-identical across two runs that allocate in the same order, so "replays to an identical state" becomes a literal memory compare.
- **[Scheduler recording](../runtime/R12-deterministic-replay.md)** ([R12](../runtime/R12-deterministic-replay.md)) — the only nondeterminism is cross-actor interleaving; R12 records the scheduler's ordering decisions through an upcall and replays them from a seed.

Determinism is not a property a test *sets up* — it is one the runner *observes*, by diffing two streams. That is only possible because [the stream is the inspection surface](runtime-inspection.md) in the first place.

## Gating fixture

A recorded concurrent test whose replay diffs to zero against its original meta stream; and — the [as-if acceptance](../runtime/R10-as-if-optimizer.md) — the whole prior corpus re-run under the optimizer producing a meta-stream diff of zero against its unoptimized run.

## Scope

- **In:** the meta-stream-diff-of-zero assertion; replay-seed wiring; the as-if optimizer's corpus-wide zero-diff acceptance check.
- **Out:** the recording infrastructure itself (R12 / replay doc 10); the allocator's deterministic-handle implementation (M7).

## Blocked on

- **R12** — blocked on the [standard-effect recording surface](../runtime/R12-deterministic-replay.md) (todo #7). A replay must reproduce effect results, which needs the standard effects' recording contracts.
- **M7** — the deterministic-handle representation is [itself open](../memory-model/determinism-and-observability.md#open-questions) (`(arena-id, offset)` width), and the as-if optimizer + multi-carrier scheduling ([R10](../runtime/R10-as-if-optimizer.md)) [must not perturb the arena order replay depends on](../memory-model/determinism-and-observability.md#open-questions) — allocator and R10 co-design.

## Open questions / to refine

- **What "byte-identical stream" means precisely.** Wallclock timestamps and elapsed durations on events vary run to run; the diff must compare the [causal content](../../meta-substrate.md#common-envelope-on-every-event) (`trace_id` ordering, payloads) and exclude the wall-time fields, or the replay is never equal. Defining the canonical comparison is part of this slice.
- **Determinism under multi-carrier** — the as-if optimizer reclassifies actors across carriers; the diff must stay zero through that reclassification, which is the optimizer's whole correctness claim.
