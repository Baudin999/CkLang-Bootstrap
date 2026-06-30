# M2 — State / stack split

| | |
|---|---|
| **Pillar** | [arenas.md](arenas.md#stack-discipline-not-a-scratch-reset) |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [M1 — Arena substrate](M1-arena-substrate.md) |
| **Co-lands with** | runtime [R8](../runtime/R8-the-floor.md) / [R9](../runtime/R9-lifetimes-supervision.md) |
| **Global slice #** | assigned at landing |

The split between the **state region** (lives as long as the actor) and the
**call stack** (transient frames, freed on return — *return is the free*, not a
per-message reset), plus the **call-slot free-list** of fixed-shape frames that
backs concurrent in-flight calls into an entry. Part of the
[memory-model cascade](README.md#the-slice-cascade).

## Goal

A call lays out its frame on the stack; on return the frame's slots free under
ordinary stack discipline. The actor's `with`-state and anything that outlives a
message live in the state region. Values that escape a frame (returned, stored in
`state`, or `send`-moved) are moved into the state region or the outgoing message;
everything else dies when the frame returns. Concurrent in-flight calls into an
entry draw from a free-list of `N` identically-shaped slots (bitmap occupancy, no
fragmentation).

## Gating fixture

An actor whose handler allocates heavily per message runs *n* messages with a
**flat** `ArenaHighWater` (no growth across messages) — each call's stack frame
frees on return. (Asserted via the [observability](determinism-and-observability.md)
events once those land; until then a high-water assertion.)

## Blocked on

1. **The call-slot overflow policy** is open in spelling
   ([arenas.md](arenas.md#overflow-is-one-concept-at-three-boundaries)): scale-out
   (spin another actor) vs. crash-and-supervise. A stateful entry cannot scale out
   transparently. Needs [actors.md](../../actors.md).
2. **"Which values escape a frame?"** is the capability question — the
   move-vs-discard decision is decided by [M4](M4-ownership-checker.md)
   ([capabilities.md](capabilities.md)). Without the capability lattice there is
   no sound rule for what may outlive a frame, and no enforcement of the
   **no-`with`-state-across-a-suspension-point** invariant that makes concurrent
   call-slots sound.

## Scope

- **In:** the state-region / call-stack split, frame free-on-return, escape
  promotion into the state region / outgoing message, the call-slot free-list.
- **Out:** the escape *checker* itself ([M4](M4-ownership-checker.md)); handles
  ([M7](M7-determinism-observability.md)).

## Open questions / to refine

- Promotion mechanism: move the storage into the state region, or copy the value?
  Interacts with the [capability move rules](capabilities.md).
- Call-slot count per entry: where it is declared on the actor's entry surface.
