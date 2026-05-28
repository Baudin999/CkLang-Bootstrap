# R2 — Bindings & control flow

| | |
|---|---|
| **Phase** | B — pure behavior (orders 7–10) |
| **Order** | 7 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R1 — Test fn execution (compiled)](R1-executor-core.md) (order 6) |
| **Front-end prerequisite** | binding / pattern resolution + control-flow result types + [TY7](../type-system/TY7-exhaustive-match-and-narrowing.md) (exhaustive match) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `00-executor.md` |

Widens the [R1](R1-executor-core.md) test-fn execution from single expressions to structured pure code: it can now thread values through bindings and branches. The Floor IR pass grows to handle these constructs (notably, `match` lowers to a decision tree); the Cranelift backend grows the corresponding emissions. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`let`, blocks, `if` / `else`, `match`, `while`, `for`, and ranges — lowered through Floor IR to Cranelift IR and executed in the compiled binary. `match` desugars to a decision tree at the Floor IR pass.

## Gating fixture

A `match` / `for` test computes the expected value.

## Front-end prerequisite

Binding and pattern resolution. Control-flow result types from the [manifest type system](../type-system/README.md) — `if` / `match` arm types are the union of each arm's synthesized type, via [tag-membership widening](../type-system/type-representation.md#the-assignability-relation). [TY7](../type-system/TY7-exhaustive-match-and-narrowing.md) (exhaustive-match checking) is a hard prerequisite for `match`: R2 trusts that an unmatched arm cannot reach eval in shipped code.

## Scope

- **In:** `let`, blocks, `if`/`else`, `match`, `while`, `for`, ranges.
- **Out:** function application and call frames (R3).

## Blocked on

Nothing — Phase B is gated only on the front-end widening above.

## Locked stance

**`match` is first-arm-wins.** Arms are tried in declaration order; the first whose pattern matches the scrutinee is taken. Exhaustiveness is [TY7](../type-system/TY7-exhaustive-match-and-narrowing.md)'s contract — if no arm matches at eval, that is a TY7 (or fixture) bug, and the walker raises `Panic::raise(Unreachable)`, the uniform catastrophic-invariant escape ([runtime.md](../../runtime.md#the-floors-two-interfaces)). The runtime does not duplicate the checker's soundness work.
