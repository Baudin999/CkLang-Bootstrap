# Executor core (eval in a behavior)

| | |
|---|---|
| **Phase** | B — the test actor (order 2): get tests running |
| **Order** | 2 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [Substrate & supervisor](substrate-and-supervisor.md) (order 1) |
| **Front-end prerequisite** | name-resolution for primitives and operators (type-check deferred — see [README · bootstrap-branch note](README.md#the-ordering-is-forced)) |
| **Global slice #** | assigned at landing (see [README · integration](README.md#how-this-integrates-with-slicesmd)) |
| **Landed-mechanics doc** | `00-executor.md` (written when this slice lands) |

The second slice of the [floor-first cascade](README.md#the-slice-cascade): the substrate ([order 1](substrate-and-supervisor.md)) already spawns an actor and runs a trivial behavior; this slice makes that **behavior evaluate a `test fn`** and emit a [`MetaStream`](../../meta-substrate.md) the [test harness](../../compiler-level-testing.md) can assert on. This is the old executor-core content, now living *inside an actor's behavior* rather than as a standalone tree-walker. Every later slice widens what a behavior can execute.

## Goal

Tree-walk evaluation of literals, arithmetic / comparison / logical operators, and the ambient `Assert::*` ops (soft `check` / `equal` / … plus the fatal `guard`); a minimal `MetaStream` (test-lifecycle + `AssertEvaluated` events); and `trap` reconciliation wired to the harness. Deliberately the smallest vertical that can execute `Assert::check(1 + 1 == 2, "arithmetic holds")`, record that it ran, and turn "it ran" into "it passed / failed."

`Assert` is **ambient** ([assert.md](../../assert.md#ambient-and-signature-invisible)) — like `Meta`, it has no effect row and no per-call DI — so the executor special-cases `Assert::*` and routes it to a built-in observation path, the same way it already emits the minimal `MetaStream`. This precedes the general effect-dispatch + auto-DI machinery (R6); ambient `Assert`/`Meta` are not user-bound effects.

This slice already covers the **assert observation** (soft asserts + `guard`) of the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis); **happy** is the default path. The unhappy and exception program-substrate modes land in R4 and R5.

## Gating fixture

A failing `Assert::guard` fires `trap<AssertViolation>`; a failing soft assert emits a failed `AssertEvaluated` the harness reads off the stream; a passing assert yields a clean stream.

## Front-end prerequisite

Name-resolution and type-check admit primitives and operators only — no bindings, no control flow, no calls. The thinnest front-end widening of the cascade: the executor "only ever evaluates what the front-end can already produce typed HIR for."

## Scope

- **In:** literal eval; arithmetic / comparison / logical ops; the ambient `Assert::*` ops (soft + `guard`); the test-lifecycle + `AssertEvaluated` `MetaStream` events; `trap` reconciliation against the harness.
- **Out:** everything from R2 on — bindings, control flow, calls, the program-substrate failure modes (unhappy, exception).

## Blocked on

Nothing. Gated **only on the front-end** — none of todo items 1, 3, 7, or 9.1 touch it. Startable as soon as name-resolution and type-check produce HIR for primitives + operators.

## Open questions / to refine

- _(refine here)_
