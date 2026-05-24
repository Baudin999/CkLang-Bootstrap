# R2 — Bindings & control flow

| | |
|---|---|
| **Phase** | A — the executor (R1–R5): get tests running |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R1 — Executor core](R1-executor-core.md) |
| **Front-end prerequisite** | binding / pattern resolution + control-flow result types |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Widens the [R1](R1-executor-core.md) runner from single expressions to structured pure code: it can now thread values through bindings and branches. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`let`, blocks, `if` / `else`, `match`, `while`, `for`, and ranges — evaluated as a tree-walk over typed HIR.

## Gating fixture

A `match` / `for` test computes the expected value.

## Front-end prerequisite

Binding and pattern resolution, plus control-flow result types (so `if` / `match` arms unify to a value type the type checker can produce HIR for).

## Scope

- **In:** `let`, blocks, `if`/`else`, `match`, `while`, `for`, ranges.
- **Out:** function application and call frames (R3).

## Blocked on

Nothing — Phase A is gated only on the front-end widening above.

## Open questions / to refine

- _(refine here)_
