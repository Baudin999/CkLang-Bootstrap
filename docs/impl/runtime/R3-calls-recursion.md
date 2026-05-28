# R3 — Calls & recursion

| | |
|---|---|
| **Phase** | B — pure behavior (orders 7–10) |
| **Order** | 8 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R2 — Bindings & control flow](R2-bindings-control-flow.md) (order 7) |
| **Front-end prerequisite** | function signatures + application + **recursion-depth annotation** (spelling open, principle locked per [[project_recursion_bounds]]) |
| **Landed-mechanics doc** | `04-the-floor.md` |

Adds the call machinery the rest of the language is built on, and locks in the **recursion-bound discipline** that makes the actor arena pass exact. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

Function application, call frames, recursion, and lambdas — lowered through Floor IR (where closures gain explicit capture lists) to Cranelift IR (direct `call` instructions, frame setup via the host ABI). Includes the `(e: MetaEvent) => …` predicates the harness's `Assert::*` combinators (e.g. `Assert::any`) consume.

**Recursion bounds** ([[project_recursion_bounds]], locked 2026-05-28): every function that participates in a cycle in the call graph must declare its maximum recursion depth. The compiler checks the call graph and rejects any cycle without a bound (E0901-family, code reserved). The bound feeds the actor arena-sizing pass as the *stack frames* term, parallel to the bounded-collection rule's *heap* term. Exceed at runtime fires `Panic::raise(StackOverflow)` (an ordinary `data composes Error`, uniform with `OutOfMemory`).

## Gating fixture

A recursive helper with a declared depth bound (e.g. `fn factorial(n: Int) -> Int recursive(16) { ... }` — exact spelling open) compiles, runs in the container, returns the expected value, emits no extra meta events. A second fixture: a recursive helper *without* a declared bound is a compile error (E0901-family). A third: a lambda predicate consumed by `Assert::any` evaluates.

## Front-end prerequisite

Function signatures and application typing.

## Scope

- **In:** function application, call frames, recursion (with mandatory depth bounds + call-graph check), lambdas (explicit captures in Floor IR), the corresponding Cranelift emissions, the E0901-family diagnostic for unbounded recursion.
- **Out:** the unhappy path (typed errors, `return`, `catch`, `defer`) — R4.
- **Open:** the recursion-bound *spelling* — annotation site and syntax — per [[project_recursion_bounds]]. The principle is locked; the form lands with this slice.

## Blocked on

The recursion-bound spelling is the only blocker — design open in [[project_recursion_bounds]]. The principle is locked, so the lowering, call-graph check, and arena-sizing pass can be designed against the principle; the spelling is plumbing.

## Open questions / to refine

- _(refine here)_
