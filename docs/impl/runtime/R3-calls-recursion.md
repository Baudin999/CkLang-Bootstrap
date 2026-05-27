# R3 — Calls & recursion

| | |
|---|---|
| **Phase** | A — the executor (R1–R5): get tests running |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R2 — Bindings & control flow](R2-bindings-control-flow.md) |
| **Front-end prerequisite** | function signatures + application |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Adds the call machinery the rest of the language is built on. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

Function application, call frames, recursion, and lambdas — including the `(e: MetaEvent) => …` predicates the harness's `Assert::*` combinators (e.g. `Assert::any`) consume.

## Gating fixture

A recursive helper + a lambda predicate evaluate.

## Front-end prerequisite

Function signatures and application typing.

## Scope

- **In:** function application, call frames, recursion, lambdas.
- **Out:** the unhappy path (typed errors, `return`, `catch`, `defer`) — R4.

## Blocked on

Nothing — Phase A is gated only on the front-end widening above.

## Open questions / to refine

- _(refine here)_
