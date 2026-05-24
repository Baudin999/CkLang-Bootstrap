# R1 — Executor core

| | |
|---|---|
| **Phase** | A — the executor (R1–R5): get tests running |
| **Status** | ⬜ not started, design locked |
| **Depends on** | — (first runtime slice) |
| **Front-end prerequisite** | name-resolution + type-check for primitives and operators only |
| **Global slice #** | assigned at landing (see [README · integration](README.md#how-this-integrates-with-slicesmd)) |
| **Landed-mechanics doc** | `00-executor.md` (written when this slice lands) |

The smallest executable vertical in the [runtime slice cascade](README.md#the-slice-cascade): enough engine to run one `test fn` and emit a [`MetaStream`](../../meta-substrate.md) the [test harness](../../compiler-level-testing.md) can assert on. Every later slice widens what this runner can execute.

## Goal

Tree-walk evaluation of literals, arithmetic / comparison / logical operators, and `assert`; a minimal `MetaStream` (test-lifecycle + assert events); and `trap` reconciliation wired to the harness. Deliberately the smallest vertical that can execute `assert 1 + 1 == 2`, record that it ran, and turn "it ran" into "it passed / failed."

This slice already covers the **invalid-state** failure mode (`assert`) of the [four-failure-mode model](../../principles.md#four-failure-modes-four-primitives); **happy** is the default path. The unhappy and exception modes land in R4 and R5.

## Gating fixture

A failing `assert` fires `trap<AssertFailed>`; a passing one yields a clean stream.

## Front-end prerequisite

Name-resolution and type-check admit primitives and operators only — no bindings, no control flow, no calls. The thinnest front-end widening of the cascade: the executor "only ever evaluates what the front-end can already produce typed HIR for."

## Scope

- **In:** literal eval; arithmetic / comparison / logical ops; `assert`; the test-lifecycle + assert `MetaStream` events; `trap` reconciliation against the harness.
- **Out:** everything from R2 on — bindings, control flow, calls, the failure modes beyond invalid-state.

## Blocked on

Nothing. Gated **only on the front-end** — none of todo items 1, 3, 7, or 9.1 touch it. Startable as soon as name-resolution and type-check produce HIR for primitives + operators.

## Open questions / to refine

- _(refine here)_
