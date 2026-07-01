# R6 — Mocked effects

| | |
|---|---|
| **Phase** | C — effects (orders 11–12) |
| **Order** | 11 |
| **Status** | 🟡 mechanism landed (E2), design locked |
| **Depends on** | [R5 — Raise path](R5-raise-path.md) (order 10) |
| **Front-end prerequisite** | effect dispatch typing (mock blocks parsed in slice 27) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `01-mock-providers.md` |

Makes effectful logic testable without any foreign code: effects stay pure CkLang. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

Effect dispatch + provider auto-DI; `test { }` mock blocks wired as **synchronous-local** providers (`state` / `fn` / `seed fn`). No floor, no FFI.

## Gating fixture

A test with a mocked effect asserts on the mock; effect-call meta events emit.

## Mechanism status

**E2 landed the dispatch mechanism** (`current-state.md` §5 slice ledger): a `test fn` that names an effect as a parameter routes the ops it (transitively) calls on that effect to the effect's bundled `test { }` **mock op fn**, not to a production provider — so a mocked effect needs no provider (an `E0503` in a run resolves cleanly under test). Resolution stays in `ck_resolve` (`resolve_effect_mock_op_bodies`); the DI algorithm stays in the driver (`ck_driver/src/compile/mock.rs` + `dispatch::build_op_dispatch`'s `mock_bindings` source, consulted ahead of the provider tree-search — composing with E1's config tie-break). Codegen routes a `Resolution::Op` dispatched to a *user* fn (the mock) to the user-call path. Gate: `tests/corpus/mock_dispatch` + `ck_driver/tests/mock_dispatch_run.rs`.

**Still to land:** mock-owned mutable `state { }` regions (**E3**), `state`/collection mutation inside a mock op (`.append`/`.clear`, **E4**), and parameterised mock ops (rejected today) — the greeter's real `Log` mock (`fn info { entries.append(…) }`) is **E5**'s integration. Fixtures for the **standard** effects (`Log`, `Net`, `Time`, …) still wait on their contracts ([todo #7](../../../todo.md)); **user-defined** effects need nothing further for the mechanism.

Design-locked throughout: DI per [effects.md](../../effects.md); mock blocks parsed in [slice 27](../slices.md).

## Scope

- **In:** effect dispatch, provider auto-DI, synchronous-local mock providers, effect-call meta events.
- **Out:** real I/O / the crossing intrinsic (R7); any floor.

## Blocked on

Nothing on the engine — the dispatch machinery is design-locked. Standard-effect *fixtures* wait on [todo #7](../../../todo.md), but the slice itself does not.

## Open questions / to refine

- _(refine here)_
