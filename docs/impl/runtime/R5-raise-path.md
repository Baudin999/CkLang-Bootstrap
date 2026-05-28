# R5 — Raise path

| | |
|---|---|
| **Phase** | B — pure behavior (orders 7–10) |
| **Order** | 10 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R4 — Unhappy path](R4-unhappy-path.md) (order 9) |
| **Front-end prerequisite** | the catastrophic-condition error types (`OutOfMemory`, `Unreachable`, `HardwareFault`, …; ordinary `data X composes Error`) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Lands the **raise** program-substrate failure mode of the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) and closes Phase B: with R5 the compiled binary covers every failure category the language has **except OOM**, which is deferred to [R11](R11-oom-panic-upcall.md) because it needs the allocator. Unwinding uses the system unwinder + the unwind tables Cranelift emits ([F2](../lowering/F2-cranelift-backend.md)); `defer` cleanup runs because the Floor IR pass (R4) already wrapped exit paths. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`Panic::raise`, the raised payload, and stack unwinding with `defer`. OOM is excluded here — it requires the floor's allocator (see [R11](R11-oom-panic-upcall.md)).

## Gating fixture

`trap<_>` fires for a deliberate `Panic::raise` (wildcard trap, mirroring `catch(e: _)`).

## Front-end prerequisite

The catastrophic-condition error types (ordinary `data X composes Error`).

## Scope

- **In:** `Panic::raise`, raised payloads, unwinding with `defer`.
- **Out:** OOM-as-raise (R11, order 16); all effectful execution (Phase C onward, orders 11+).

## Blocked on

Nothing — Phase B is gated only on the front-end widening above. With R5 landed the early corpus can assert against every failure path the language has, which is what makes it trustworthy.

## Open questions / to refine

- _(refine here)_
