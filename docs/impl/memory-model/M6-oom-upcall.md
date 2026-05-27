# M6 — OOM upcall

| | |
|---|---|
| **Pillar** | [arenas.md](arenas.md) (the failure path) |
| **Status** | ⬜ not started (design locked) |
| **Depends on** | [M1 — Arena substrate](M1-arena-substrate.md) |
| **Co-lands with** | runtime [R11 — OOM → panic upcall](../runtime/R11-oom-panic-upcall.md) |
| **Global slice #** | assigned at landing |

When the arena cannot obtain memory, that is the catastrophic out-of-memory
path — surfaced as a **first-class panic**, not a process abort. This is the
allocator side of runtime [R11](../runtime/R11-oom-panic-upcall.md). Part of the
[memory-model cascade](README.md#the-slice-cascade).

## Goal

A `push` / allocation that fails on page-map exhaustion **upcalls** a first-class
`Exception::OutOfMemory` (a panic that breaks the stack to a `catch`), instead of
aborting. This is why the buffer surface has no `or OutOfMemory` return arm — OOM
is not an accountable, locally-handled error but the
[exception failure mode](../../principles.md#failure-modes-and-the-observation-axis)
([type_buffer.md](../../stdlib/type_buffer.md) states this).

## Gating fixture

`trap<Exception::OutOfMemory>` fires under a deliberately constrained arena — the
same fixture as runtime [R11](../runtime/R11-oom-panic-upcall.md).

## Mechanism status

Design-locked: the allocator-upcalls-the-runtime path is the floor's second
interface ([runtime.md · the floor's two interfaces](../../runtime.md#the-floors-two-interfaces)),
and R11 is ⬜ in the [runtime cascade](../runtime/README.md). M6 is its allocator
half.

## Scope

- **In:** arena page-map-failure detection; the upcall that raises
  `Exception::OutOfMemory`.
- **Out:** recording/replaying an OOM ([M7](M7-determinism-observability.md) /
  [R12](../runtime/R12-deterministic-replay.md)); supervision response to an
  OOM-killed actor (runtime [R9](../runtime/R9-lifetimes-supervision.md)).

## Open questions / to refine

- Which allocation sites can upcall, and whether the scratch reset path has any
  failure mode of its own (a reset frees, so it should not).
- Interaction with `with_capacity` — a front-loaded reservation is the natural
  place to surface OOM early.
