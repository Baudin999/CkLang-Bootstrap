# R5 — Raise path

| | |
|---|---|
| **Phase** | A — the executor (R1–R5): get tests running |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R4 — Unhappy path](R4-unhappy-path.md) |
| **Front-end prerequisite** | the catastrophic-condition error types (`OutOfMemory`, `Unreachable`, `HardwareFault`, …; ordinary `data X composes Error`) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Lands the **raise** program-substrate failure mode of the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) and closes Phase A: with R5 the runner covers every failure category the language has **except OOM**, which is deferred to [R11](R11-oom-panic-upcall.md) because it needs the allocator. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`Panic::raise`, the raised payload, and stack unwinding with `defer`. OOM is excluded here — it requires the floor's allocator (see [R11](R11-oom-panic-upcall.md)).

## Gating fixture

`trap<_>` fires for a deliberate `Panic::raise` (wildcard trap, mirroring `catch(e: _)`).

## Front-end prerequisite

The catastrophic-condition error types (ordinary `data X composes Error`).

## Scope

- **In:** `Panic::raise`, raised payloads, unwinding with `defer`.
- **Out:** OOM-as-raise (R11); all effectful execution (Phase B onward).

## Blocked on

Nothing — Phase A is gated only on the front-end widening above. With R5 landed the early corpus can assert against every failure path the language has, which is what makes it trustworthy.

## Open questions / to refine

- _(refine here)_
