# R6 — Mocked effects

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The **Supervisor is the root actor** (not a `run` protocol/mechanism), the **Mailbox is the floor ring**, and the boot entry belongs in `Bootstrap.ck` **source** (a driver-hand-synthesized Floor-IR entry is drift). Read any "the floor library is `ck_rt`", "links against `ck_rt`", or `ck_rt_*`-as-live-floor below (e.g. `ck_rt_alloc` / `ck_rt_run_test`) as the CkLang floor over raw syscalls (host-side wire decoding now lives in `ck_wire`). Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

| | |
|---|---|
| **Phase** | C — effects (orders 11–12) |
| **Order** | 11 |
| **Status** | 🟢 complete through the greeter integration (E2–E5): mechanism + state read + state mutation + seed execution + parameterised mock ops + record-element read-back; the greeter `test fn` passes end-to-end (Phase 2 DoD), design locked |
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

**E4 landed mock-owned state MUTATION + method-call-sugar lowering + `seed fn` execution.** `receiver.append(elem)` / `receiver.clear()` resolved to `ck_hir::ExprKind::MethodCall` but did not lower; F1 now classifies the interned method name into a new `floor_ir::ExprKind::ListMutate` (the driver supplies the `append`/`clear` names via `ck_lower::lower_body_with` + `ListMethods`, so codegen needs no interner). A `List` state field became a mutable **`(ptr, len)` header** (the `ptr` word stays first, so E3 index-reads are unchanged); `.append` is **copy-grow** (a fresh `(len+1)*stride` arena buffer per append + `memcpy`, no capacity amortization — the growable interim, *not* the bounded `List<T, N>` static-N slot, shortcut C) and **element-stride-generic** (stride read from the appended value, so E5's record element rides the same path), and `.clear` resets `len` to 0. The empty-`[]` element `(stride, repr)` comes from the declared `List<T>` annotation (lifted by the driver). `seed fn`s resolve via `ck_resolve::resolve_effect_mock_seed_bodies`, lower like op fns, and run **once at test entry — after every region init, before the test body** (`seed_keyword` / `mock_testing_model`: setup-only, the test never calls them). Gate: `tests/corpus/mock_mutate` + `ck_driver/tests/mock_mutate_run.rs`.

**E5 landed the greeter integration — the Phase 2 Definition of Done.** The real
stdlib `Log` mock now works end-to-end: `ckc test tests/corpus/greeter` runs
`greet_uses_the_name` and it **passes**. Two pieces closed the gap:

1. **Parameterised mock op fns.** A mock op `fn info(msg: String)` is lowered like
   an S1 user fn (its parameter types lifted off the signature, manifest), and the
   effect call `Log::info("Hi, " + name)` threads its argument into `msg` — the
   dispatch already routed the op to the mock fn (E2) and `emit_user_call` already
   threads the call's args, so the driver only had to stop rejecting param'd ops
   and lift their types. One wrinkle: a mock op body is resolved with the
   `test { }` items (state fields / seeds / ops) bound as an outer frame first, so
   the op's own parameters start at `LocalId(item_count)`; the driver supplies that
   `param_base` so codegen binds `msg` above the state fields' locals
   (`entries` = `LocalId(0)`). Lift stays in `ck_resolve`
   (`lift_required_type_ref`); the base + rejection-removal are the driver's
   (`compile/mock.rs`); the `param_base`-offset binding is `ck_lower`'s
   (`codegen/user_fn.rs`).
2. **Record-element read-back off a region list.** `entries: List<LogLine>` is a
   region `List` field whose elements are **records** (`LogLine { level: LogLevel,
   message: String }`). The append (`entries.append(LogLine { … })`) already rode
   E4's stride-generic `.append` (stride from the constructed record). The read
   `l.entries[0].message` / `.level` needed the record's field layout at the read
   site — which the empty-`[]` initializer and codegen (no record-type info) can't
   supply — so the **driver** computes each `List<T>` field's element layout from
   the declared element type (`ck_types` + the interner's record / `data` tables)
   and hands codegen an `ElemLayout` (`Scalar(Int|Str|Variant)` or
   `Record(fields)`); `ck_lower` turns a record layout into contiguous field slots
   (offset + `FieldRepr`), and a new `try_emit_region_record_field` computes
   `buffer + index*stride`, finds the named field, and loads its words — a `String`
   field to a `String ==` (P2.5), a variant field to a tag compare (P2.3). Layout
   computation stays in the driver (`compile/mock.rs`, `ck_lower ↛ ck_resolve`
   held); the read emit is `ck_lower`'s (`codegen/{list,record,mock_state}.rs`).

A supporting resolver fix landed with E5: a **module-qualified variant path**
`Log::LogLevel::Info` (three segments) now resolves to `Resolution::Variant` in
`ck_resolve` (`paths.rs::resolve_module_variant`, mirroring the same-module
`LogLevel::Info`), where it was previously deferred to `Unresolved` — the greeter
test's `.level` RHS operand needs it.

Gate: `tests/corpus/greeter` + `ck_driver/tests/greeter_test_run.rs` (Docker) —
`TestPassed { "greet_uses_the_name" }` and the two passing `AssertEvaluated`
(`"greets the given name"`, `"greeting is logged at Info level"`).

**Shared test-object emission — multiple tests share fn code + mock state (P2.6).**
Every `test fn` in an app compiles into ONE object. Previously each test re-emitted
its reachable user fns, its bundled mock op fns, and its mock-state region, so two
tests that shared a user fn (`greet`) or dispatched to the same mock op (`Log::info`)
— the greeter shape — re-emitted the same `ck_user_fn_<id>` / `ck_mock_state_<id>`
symbol and Cranelift rejected the object (`Duplicate definition of identifier:
ck_user_fn_28`). Now shared code is emitted **once**: each effect's mock is lowered a
single time (stable `FnId`s + one `ck_mock_state_<effect>` region handle per effect),
the deduped union of every reachable user + mock op fn is declared/defined once, and
one merged dispatch covers all bodies. Only the per-test behavior fn and its projecting
param locals stay per test.

**Freshness** comes from re-init + sequential execution, not per-test symbols: the
generated `main` calls `ck_rt_run_test` one test at a time (one thread, a fresh arena
per test via `install`/`reclaim`), and each test's behavior re-inits its regions from
the `state { }` initializers at its own entry — so the one shared handle always
addresses the running test's fresh region (per [effects.md](../../effects.md) "state
is fresh per test invocation"; no bleed, arena reclaimed wholesale). The driver
lowers mocks per-effect (`mock.rs::lower_effect_mock_shared`) and hands codegen the
deduped `SharedTestArtifacts`; codegen (`test_object.rs`) emits them once. `ck_lower ↛
ck_resolve` and the `ck_types` surface are unchanged. Gates:
`tests/corpus/mock_two_tests` (self-contained `Bag`: two tests share `store` +
`Bag::push` + the region, each stores a distinct value and asserts its own `xs[0]`) +
`ck_driver/tests/mock_two_tests_run.rs`; and `tests/corpus/greeter_two_tests` (the
exact user scenario — the greeter with two `Log` tests both calling `greet` →
`Log::info`, reading back distinct captured lines) + `greeter_two_tests_run.rs`.

**Still open (follow-ups, not blockers):** bounded `List<T, N>` static-N sizing
(shortcut C — still the growable copy-grow interim); nested-record / payload-carrying-variant record elements (the read
layout supports only scalar record fields today); fixtures for the other standard
effects (`Net`, `Time`, …) still wait on their contracts ([standard effect contracts](../../effects.md)).

Design-locked throughout: DI per [effects.md](../../effects.md); mock blocks parsed in [slice 27](../slices.md).

## Scope

- **In:** effect dispatch, provider auto-DI, synchronous-local mock providers, effect-call meta events.
- **Out:** real I/O / the crossing intrinsic (R7); any floor.

## Blocked on

Nothing on the engine — the dispatch machinery is design-locked. Standard-effect *fixtures* wait on [standard effect contracts](../../effects.md), but the slice itself does not.

## Open questions / to refine

- _(refine here)_
