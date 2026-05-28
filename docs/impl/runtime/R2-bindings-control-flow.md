# R2 — Bindings & control flow

| | |
|---|---|
| **Phase** | C — pure behavior, all failure modes (orders 3–6): widen the runner |
| **Order** | 3 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R1 — Executor core](R1-executor-core.md) (order 2) |
| **Front-end prerequisite** | binding / pattern resolution + control-flow result types + [TY7](../type-system/TY7-exhaustive-match-and-narrowing.md) (exhaustive match) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Widens the [R1](R1-executor-core.md) runner from single expressions to structured pure code: it can now thread values through bindings and branches. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`let`, blocks, `if` / `else`, `match`, `while`, `for`, and ranges — evaluated as a tree-walk over typed HIR.

## Gating fixture

A `match` / `for` test computes the expected value.

## Front-end prerequisite

Binding and pattern resolution. Control-flow result types from the [manifest type system](../type-system/README.md) — `if` / `match` arm types are the union of each arm's synthesized type, via [tag-membership widening](../type-system/type-representation.md#the-assignability-relation). [TY7](../type-system/TY7-exhaustive-match-and-narrowing.md) (exhaustive-match checking) is a hard prerequisite for `match`: R2 trusts that an unmatched arm cannot reach eval in shipped code.

## Scope

- **In:** `let`, blocks, `if`/`else`, `match`, `while`, `for`, ranges.
- **Out:** function application and call frames (R3).

## Blocked on

Nothing — Phase C is gated only on the front-end widening above.

## Locked stance

**`match` is first-arm-wins.** Arms are tried in declaration order; the first whose pattern matches the scrutinee is taken. Exhaustiveness is [TY7](../type-system/TY7-exhaustive-match-and-narrowing.md)'s contract — if no arm matches at eval, that is a TY7 (or fixture) bug, and the walker raises `Panic::raise(Unreachable)`, the uniform catastrophic-invariant escape ([runtime.md](../../runtime.md#the-floors-two-interfaces)). The runtime does not duplicate the checker's soundness work.
