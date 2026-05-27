# M7 — Determinism & observability

| | |
|---|---|
| **Pillar** | [determinism-and-observability.md](determinism-and-observability.md) |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [M1 — Arena substrate](M1-arena-substrate.md) |
| **Co-lands with** | runtime [R12 — deterministic replay](../runtime/R12-deterministic-replay.md); the `MetaEvent` extension |
| **Global slice #** | assigned at landing |

The two CkLang-unique payoffs: **arena-relative handles** that make heaps
replay-stable, and **allocation telemetry** on the meta substrate that makes leaks
and churn *observed* rather than hunted. Part of the
[memory-model cascade](README.md#the-slice-cascade).

## Goal

- **Determinism:** intra-arena references are `(arena-id, offset)` handles, not
  raw pointers, so an arena is relocatable, snapshot-able by `memcpy`, and
  byte-identical across runs that allocate in the same order. R12's "replays to an
  identical state" check becomes a literal memory compare.
- **Observability:** the allocator emits `ArenaHighWater` / `MessageAllocated` /
  `BufferFrozen` / `ArenaReclaimed` to the [meta stream](../../meta-substrate.md),
  so a leak is "high-water grows every message" and churn is "`MessageAllocated`
  climbs with input size" — read directly by the AI's verify-and-adapt loop.

## Gating fixture

- A recorded concurrent test replays to a **byte-identical** arena (memory
  compare), strengthening R12's gate.
- A handler with a leak shows a monotonically rising `ArenaHighWater` on the meta
  stream; a healthy one shows it flat (the [M2 scratch reset](M2-scratch-arena.md)
  working, made visible).

## Blocked on

- **The `MetaEvent` sum type must gain the allocation variants** — a design change
  in [meta-substrate.md](../../meta-substrate.md#the-closed-metaevent-sum-type),
  not a unilateral addition here.
- **R12's replay design** ([R12](../runtime/R12-deterministic-replay.md), 🚫) and
  the standard-effect recording surface it depends on.

## Scope

- **In:** arena-relative handle representation; replay-stable layout; the four
  allocation meta events, gated by
  [mode-based emission](../../meta-substrate.md#mode-based-emission).
- **Out:** the scheduler-ordering record/replay itself (that is
  [R12](../runtime/R12-deterministic-replay.md)); cross-actor interleaving
  determinism (R12 at the scheduler).

## Open questions / to refine

- Handle width. Handles are intra-arena only — a `send` serializes, so there are
  no cross-actor references; only a `tag` / `ActorId` identity crosses
  ([capabilities.md](capabilities.md)).
- Emission overhead: per-message aggregates vs. point events; sampling.
- **Determinism under multi-carrier** — the as-if optimizer + work-stealing
  ([R10](../runtime/R10-as-if-optimizer.md)) must not perturb the arena order
  replay depends on; allocator and R10 co-design here.
