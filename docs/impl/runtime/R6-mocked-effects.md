# R6 — Mocked effects

| | |
|---|---|
| **Phase** | C — effects (orders 11–12) |
| **Order** | 11 |
| **Status** | 🟡 mechanism + state read landed (E2–E3), design locked |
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

**E3 landed the mock-owned state region — allocate, initialize, and READ (no mutation).** Each mocked effect parameter gets a per-instance state region, laid out record-style (`docs/impl/memory-model/arenas.md`: field size = value width, contiguous offsets, no header, no GC — reusing `ck_lower`'s `record.rs` static-frame writer). It is `ck_rt_alloc`ed in the arena at test entry, initialized from the `state { }` field initializers (a `List` field stores a buffer pointer word, its buffer built exactly as a list literal), and its base pointer stored into a per-effect **global handle** (`ck_mock_state_<effect>`) so every body that names the mock reaches the *same* region. The region is then readable **two ways**: (1) in the **test body** via `param.field` (`s.count`, `s.items[0]`) — a projection off the region param, and (2) in a **mock op body** via a bare sibling reference (`count`) — the resolver already binds the test-block state fields as `LocalId(i)` (declaration order) above the op body. No front-end change was needed: a projection off an effect-typed param fail-softs to `Ty::Unknown` in `ck_types` (silently, like any opaque receiver), so resolution + codegen carry it. Resolution stays in `ck_resolve` (new public `resolve_effect_mock_state`); layout / global / region-init / reads are `ck_lower`'s (`codegen/mock_state.rs`). The global handle IS the base pointer E4 mutates through. Gate: `tests/corpus/mock_state` + `ck_driver/tests/mock_state_run.rs`.

**Still to land:** `state`/collection **mutation** inside a mock op (`.append`/`.clear`, **E4**), `seed fn` *execution* (mutates state → E4), and parameterised mock ops (rejected today) — the greeter's real `Log` mock (`fn info { entries.append(…) }`) is **E5**'s integration. Fixtures for the **standard** effects (`Log`, `Net`, `Time`, …) still wait on their contracts ([todo #7](../../../todo.md)); **user-defined** effects need nothing further for the mechanism.

Design-locked throughout: DI per [effects.md](../../effects.md); mock blocks parsed in [slice 27](../slices.md).

## Scope

- **In:** effect dispatch, provider auto-DI, synchronous-local mock providers, effect-call meta events.
- **Out:** real I/O / the crossing intrinsic (R7); any floor.

## Blocked on

Nothing on the engine — the dispatch machinery is design-locked. Standard-effect *fixtures* wait on [todo #7](../../../todo.md), but the slice itself does not.

## Open questions / to refine

- _(refine here)_
