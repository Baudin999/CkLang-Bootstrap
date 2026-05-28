# R4 — Unhappy path

| | |
|---|---|
| **Phase** | B — pure behavior (orders 7–10) |
| **Order** | 9 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R3 — Calls & recursion](R3-calls-recursion.md) (order 8) |
| **Front-end prerequisite** | error-row typing (brushes the [effect graph](../../effects.md)) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Lands the **unhappy** program-substrate failure mode of the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) — typed errors that are *returned* in the type, distinct from errors that are *raised* via `Panic::raise` (R5). Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

Typed error values, `return`, `catch`, `defer`, and error propagation.

## Gating fixture

`trap<UserError>` fires; `defer` runs on the error path.

## Front-end prerequisite

Error-row typing — the first runtime slice that brushes the [effect graph](../../effects.md).

## Scope

- **In:** typed error values, `return`, `catch`, `defer`, error propagation.
- **Out:** the raise (`Panic::raise`) path — R5.

## Blocked on

Nothing — Phase B is gated only on the front-end widening above. **`defer` is desugared in the Floor IR pass** ([[project_cranelift_container_runtime]] decision) — Cranelift sees cleanup-wrapped exit paths, not a `defer` construct.

## Open questions / to refine

- _(refine here)_
