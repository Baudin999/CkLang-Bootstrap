# R6 — Mocked effects

| | |
|---|---|
| **Phase** | B — mocked effects (R6): hermetic effectful tests |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R5 — Exception path](R5-exception-path.md) |
| **Front-end prerequisite** | effect dispatch typing (mock blocks parsed in slice 27) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `01-mock-providers.md` |

Makes effectful logic testable without any foreign code: effects stay pure CkLang. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

Effect dispatch + provider auto-DI; `test { }` mock blocks wired as **synchronous-local** providers (`state` / `fn` / `seed fn`). No floor, no FFI.

## Gating fixture

A test with a mocked effect asserts on the mock; effect-call meta events emit.

## Mechanism status

Design-locked: DI per [effects.md](../../effects.md); mock blocks parsed in [slice 27](../slices.md). Fixtures for the **standard** effects (`Log`, `Net`, `Time`, …) wait on their contracts ([todo #7](../../../todo.md)); **user-defined** effects need nothing further.

## Scope

- **In:** effect dispatch, provider auto-DI, synchronous-local mock providers, effect-call meta events.
- **Out:** real I/O / the crossing intrinsic (R7); any floor.

## Blocked on

Nothing on the engine — the dispatch machinery is design-locked. Standard-effect *fixtures* wait on [todo #7](../../../todo.md), but the slice itself does not.

## Open questions / to refine

- _(refine here)_
