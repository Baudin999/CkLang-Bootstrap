# M1 — Arena substrate

| | |
|---|---|
| **Pillar** | [arenas.md](arenas.md) |
| **Status** | ⬜ not started (design locked: [no GC](../../principles.md#no-gc)) |
| **Depends on** | — (the foundation slice) |
| **Co-lands with** | runtime [R8 — the floor](../runtime/R8-the-floor.md) (its `arena alloc`) |
| **Global slice #** | assigned at landing |

The substrate everything else stands on: an **arena per actor** — the hard
boundary around that actor's [static frame layouts](arenas.md#static-frame-layout-not-a-heap)
— reclaimed whole when the actor dies. Implements the committed
[no-GC](../../principles.md#no-gc) stance. Part of the
[memory-model cascade](README.md#the-slice-cascade).

## Goal

One arena boundary per actor; the compiler computes the frame layout inside it
(fixed `(offset, size)` slots, no surface allocator — a bump cursor only where an
allocation count is data-dependent within a bound); actor death drops the arena
in one operation (no per-object free, no tracing). The runtime floor lays out and
frees *through* this.

## Gating fixture

An actor allocates during its lifetime and terminates; the arena is freed
wholesale and an `ActorTerminated` meta event marks the reclaim. No leak across a
spawn/death cycle (verifiable once [observability](determinism-and-observability.md)
lands; until then, an allocator-level assertion).

## Mechanism status

Design-locked: [no GC](../../principles.md#no-gc) and per-actor lifetime
([types.md · actor-bounded resources](../../types.md#actor-bounded-resources)).
The arena layout machinery and the `send` transport are **one big-bang** at the floor
([runtime.md · the native floor](../../runtime.md#the-native-floor)) — so this
slice's machinery lands *inside* [R8](../runtime/R8-the-floor.md); this file is its
substrate view.

## Coupling note

R8 is itself 🚫 (blocked on the `spawn` return surface,
[todo #1](../../../todo.md)). M1's *design* is locked, but it cannot land before
R8 unblocks, because there is no actor to own an arena until the floor exists. In
the pure-executor era ([R1–R7](../runtime/README.md)) allocation uses the host
allocator; M1 replaces that at the floor. As of runtime slice S2 that interim
allocator exists concretely — `ck_rt::entry::ck_rt_alloc(n) -> *mut u8`, a host
`std::alloc`-backed leaf with no `free` (host-alloc-until-exit), which codegen
composes with `memcpy` for String concatenation and Phase 2 reuses for records /
collections. M1/R8 supersedes this leaf with per-actor arena allocation and
wholesale reclaim.

## Scope

- **In:** the arena boundary, per-actor static frame layout, whole-arena discard
  on death, the layout/free interface the floor calls.
- **Out:** the state/stack split ([M2](M2-scratch-arena.md)); arena-relative handles +
  determinism ([M7](M7-determinism-observability.md)); the capability rules for
  what crosses arenas ([M4](M4-ownership-checker.md)).

## Open questions / to refine

- Growth strategy (chained blocks vs. realloc) and large-object handling — see
  [arenas.md](arenas.md#large-objects-and-growth).
- Exact split of work landed here vs. inside the R8 big-bang.
