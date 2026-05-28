# R11 — OOM → panic upcall

| | |
|---|---|
| **Phase** | F — upcalls (orders 11–12): failure-mode and replay |
| **Order** | 11 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R8 — the rest of the floor](R8-the-floor.md) (the allocator, order 10) · [R5 — Raise path](R5-raise-path.md) (`Panic::raise`, order 6) |
| **Front-end prerequisite** | (none beyond R5 — the catastrophic-condition error types: `OutOfMemory`, `Unreachable`, `HardwareFault`, …) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `04-upcalls.md` |

Makes OOM a first-class panic — the one failure mode Phase C deferred. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

The allocator upcalls a first-class `panic` on page-map failure instead of aborting (see [runtime.md · the floor's two interfaces](../../runtime.md#the-floors-two-interfaces)). Completes the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) at runtime.

## Gating fixture

`trap<OutOfMemory>` fires under a constrained arena.

## Scope

- **In:** the allocator → panic upcall on page-map failure.
- **Out:** deterministic replay (R12).

## Blocked on

Nothing on the design (the upcall interface is locked in [runtime.md](../../runtime.md#the-floors-two-interfaces)), but it needs the allocator that lands in [R8](R8-the-floor.md), so it sequences after the floor.

## Open questions / to refine

- _(refine here)_
