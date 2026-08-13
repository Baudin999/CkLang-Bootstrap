# Effects

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

---

## SOLL

### An effect is a named side-effect surface

There is no umbrella `Io`. Each side effect is its own named effect, and a
function that uses one must declare it in its `effect` row.

Two kinds:

- **operation effects** — callable as `EffectName::op(args)`;
- **marker effects** — no body, raised implicitly (`Alloc<Ctx>`).

Overloading is allowed **only** inside effect declarations, and in the standard
set only for `Panic::raise`.

`Meta` ships with a built-in default provider, resolves with zero
configuration, and is never named in an effect row.

### The `test` block is mandatory

An `effect` declaration's body is operation signatures **plus a `test` block**.
The compiler refuses an effect without one: the interface's mock *is* the mock
for every consumer that resolves to it.

The block has three member kinds — `state {}`, `fn` (a contract impl), and
`seed fn` (setup only, never read back; `seed` is a hard keyword, locked
2026-05-28). Each test parameter is a fresh mock instance; inspection reads
`state` fields directly with `.`, never through an accessor; seeding runs
automatically before the test body, and the test never calls `seed fn` itself.

Custom mocks are provider modules (`mod X provides Effect`) named in a test's
parameter type.

### Effect rows are local, exact and inferred — LOCKED (2026-05-27)

A function's `effect` row must equal the set of effects it incurs **directly**.
Transitive effects are inferred by the effect graph and never restated. It is a
two-sided invariant: `E0413` for under-declaring, a reserved `E05xx` for
over-declaring. — `docs/effect-rows.md:1-18`

### Resolution to a provider

An effect name resolves to a concrete provider named directly in the row, or —
when the interface is named — to the sole implementation, or to a
config-selected one among several, or it is a compile error when zero exist.

`config.{env}.ck`'s `Effect <- Provider` is the per-environment tie-breaker for
the multi-implementation case only. It is never per-actor. Test runs ignore
`config.*.ck` entirely and resolve to the bundled mocks.

Composed effects declare a `permits` capability budget bounding which effects
their providers may use beyond the always-permitted set (`Alloc<_>`, `Meta`,
`Panic`).

`Assert` is an ordinary effect on this machinery, not an exception to it: a
`test fn` names `effect Assert` in its row and `Assert::check(cond, msg)` sends
to the Assert actor (owner ruling, 2026-08-13). The earlier
"ambient and signature-invisible" carve-out is overturned — see
[meta-stream.md](meta-stream.md).

Effect names are project-globally unique across the build target and all
dependencies, enforced before type checking, `E0501` on collision.

### Reactive values may be implicit; effects may not

A derived value may be implicit and pure. An effect must be explicit and
message-triggered — there is no assignment-triggered side effect.
— `docs/ui/reactivity.md:91-106`

---

## IST

### Where it lives

`src/rust/crates/ck_resolve/src/effects.rs` carries the annotation flow; the
provider table is `ck_resolve`'s C2 surface.

### Gates

| what | gate |
|---|---|
| effect-name uniqueness and provider resolution fixtures | `tests/resolve/`, `ck_driver/tests/conformance.rs` |
| a mocked effect reaches the binary | `ck_driver/tests/log_interface_run.rs`, `fs8_default_run.rs` |
| corpus apps with real effect wiring | `tests/corpus/todo_effect/`, `ck_driver/tests/corpus_run.rs` |
| capability budget rules | `architecture/caps.rs` |

### Cells

`effect_row_is_not_checked_yet` is the marker cell for the unbuilt
over-declaration check. `effect_declaration_without_a_test_block` pins the
mandatory-`test`-block law at the declaration. There are no
provider-resolution cells: probe before asserting, and the probe becomes a
cell.

There is a **deliberate planted defect** in `tests/corpus/greeter/Main.ck`: a
`spawn` that over-declares `effect Log`, left there specifically to trip the
over-declaration check when it lands. Do not clean it up.
— `docs/effect-rows.md:42-52`

---

## Open (owner)

- Higher-order effect polymorphism — a callee's row being generic over its
  callback's effects — is unsolved and deferred to the effect-graph stage.
  `docs/effect-rows.md:38-40`
- Full operation contracts for `Net`, `Rand` and `Proc` are part of the pending
  stdlib design pass; `Async`'s design is open entirely.
- Provider-versus-contract signature coherence checking is designed and
  deferred.
- Provider value injection, the config error-code range, the `CK_ENV` CLI
  mechanism and the value-typing surface are all pending in the configuration
  layer.
