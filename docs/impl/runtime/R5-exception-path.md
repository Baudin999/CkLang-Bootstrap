# R5 — Exception path

| | |
|---|---|
| **Phase** | A — the executor (R1–R5): get tests running |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R4 — Unhappy path](R4-unhappy-path.md) |
| **Front-end prerequisite** | the `Exception` types |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Lands the **exception** program-substrate failure mode of the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) and closes Phase A: with R5 the runner covers every failure category the language has **except OOM**, which is deferred to [R11](R11-oom-panic-upcall.md) because it needs the allocator. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`panic`, `Exception` payloads, and stack unwinding with `defer`. OOM is excluded here — it requires the floor's allocator (see [R11](R11-oom-panic-upcall.md)).

## Gating fixture

`trap<Exception::*>` fires for a deliberate `panic`.

## Front-end prerequisite

The `Exception` types.

## Scope

- **In:** `panic`, `Exception` payloads, unwinding with `defer`.
- **Out:** OOM-as-panic (R11); all effectful execution (Phase B onward).

## Blocked on

Nothing — Phase A is gated only on the front-end widening above. With R5 landed the early corpus can assert against every failure path the language has, which is what makes it trustworthy.

## Open questions / to refine

- _(refine here)_
