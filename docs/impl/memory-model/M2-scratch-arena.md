# M2 — Scratch arena

| | |
|---|---|
| **Pillar** | [arenas.md](arenas.md#proposed-the-two-tier-arena) |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [M1 — Arena substrate](M1-arena-substrate.md) |
| **Co-lands with** | runtime [R8](../runtime/R8-the-floor.md) / [R9](../runtime/R9-lifetimes-supervision.md) |
| **Global slice #** | assigned at landing |

The **two-tier split**: a persistent *state* arena that lives as long as the
actor, and a *scratch* arena reset to zero after every message handler returns —
so per-message allocation produces no steady-state growth (the frame-allocator
pattern). Part of the [memory-model cascade](README.md#the-slice-cascade).

## Goal

A message handler allocates from scratch; on return the scratch cursor rewinds to
zero. Values that escape the message (returned, stored in `state`, or `send`-moved)
are promoted to / copied into the state arena or the outgoing message; everything
else dies with the reset.

## Gating fixture

An actor whose handler allocates heavily per message runs *n* messages with a
**flat** `ArenaHighWater` (no growth across messages) — the scratch resets each
turn. (Asserted via the [observability](determinism-and-observability.md) events
once those land; until then an allocator high-water assertion.)

## Blocked on

Two things, both open:

1. **The two-tier split is a proposal**, not yet locked in `../`
   ([arenas.md](arenas.md#proposed-the-two-tier-arena)). It must graduate into the
   ownership-model design pass before implementation.
2. **"Which values escape the message?"** is the capability question — the
   promote-vs-discard decision is decided by [M4](M4-ownership-checker.md)
   ([capabilities.md](capabilities.md)). Without the capability lattice there is no
   sound rule for what may be reset.

## Scope

- **In:** the scratch arena, per-message reset, escape promotion into the state
  arena / outgoing message.
- **Out:** the escape *checker* itself ([M4](M4-ownership-checker.md)); handles
  ([M7](M7-determinism-observability.md)).

## Open questions / to refine

- Reset granularity: per message only, or also per `spawn`-scoped sub-task?
- Promotion mechanism: move the block into the state arena, or copy the value?
  Interacts with the [capability move rules](capabilities.md).
