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

### Module providers vs actor providers

A provider is a **module** — `mod X provides E`, whose top-level `fn`s are the
operation implementations — **or an actor** — `actor X provides E { … }`, for a
provider that needs its own state, mailbox or supervision.

The split is forced, not stylistic: a module is a namespace with no region and
no lifecycle, so it cannot hold state (a module-level `let mut` is not a
declaration form at all), while an actor's `let mut` bindings *are* its state.
An in-memory store, a connection pool, a client holding a socket: all actors.

Both forms bind identically — the provider is the module, and its operations
are the module-scope `fn`s the page ends up with. Only what carries the clause
differs.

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
[meta-stream.md](meta-stream.md). Its operations carry **no provider**, on the
`Panic::raise` precedent: they are compiler-lowered, because the assert tier
materializes the predicate's own source text, which no CkLang surface can
spell. That is a lowering fact, not a resolution carve-out — the declaration,
the name, and the uniqueness rule are all ordinary.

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

### Provider DI runs at `ckc check`, not only at build

The resolution algorithm is one function over `(OpId, call span)` pairs
(`ck_driver::dispatch::resolve_ops`), fed from two places: the emit path walks
lowered Floor IR because that is what it has, and the check path walks the
resolved HIR because `ckc check` never lowers. Same provider table, same
config, same diagnostics — two callers of one law, never two laws.

It used to run on the emit path alone, so `ckc check` called a program clean and
`ckc run` then refused it. That is a defect twice over: the two commands
disagreed about whether a program is well-formed, and the failure was
**untestable** — the capability matrix declares what the front end says or what
a run does, and had no form for "clean, then the build fails".

Two effects are excluded, and the set is stated once
(`ck_driver::compile::maps::compiler_lowered_ops`): `Assert::*` and
`Panic::raise` are lowered by the compiler, so there is no provider to find. The
emit path never had to name `Panic::raise` because LC10 has already rewritten it
by the time Floor IR exists; the check path sees it, which is exactly why the
fact needs stating rather than being implicit in an IR's shape.

| code | where | what |
|---|---|---|
| `E0502` | the `provides` clause | the clause names an effect nothing declares |
| `E0507` | the `provides` clause | the provider supplies no `fn` for an operation |
| `E0503` | the call site | the call cannot resolve (no provider, or none supplying it) |
| `E0504` / `E0505` | the call site | a two-or-more-provider tie config does not break; or a stateful provider's declared instances do not resolve to exactly one |
| `E0508` | the call site | a stateful provider operation whose provider PLACEMENT does not reach the call |

`E0507` and `E0503` are two halves of one fact, reported at both ends: what is
missing, and which call fell over it.

`E0504` / `E0505` carry two laws under one code each, and the pairing is the
owner's mapping (2026-08-13), not an overload of convenience: both are "the
binding does not resolve to exactly one thing" — a provider tie for the module
form, an INSTANCE tie for a stateful actor provider (`E0504` for more than one
declared, `E0505` for a provider that cannot service the call at all: none
declared, or one that is transient). `E0508` is the third law and gets its own
code because its fix is nowhere near the other two — it is about what the
compiler could PLACE, not about what was declared. It meant "wrong caller
position" until owner ruling #47 (2026-08-14) placed the root Supervisor and
took the caller out of the decision; one code, one fact, restated at the builder
(`ck_driver::dispatch::unreachable_placement`). Its retirement is named: when
sizes S3 places everything a program can start, the state it guards becomes
unwritable and the code retires with its cell.

### Rows denote; they are not yet checked

`collect_project_effects` walks the closure twice: once to build the table, once
to resolve every written row against it — **E0506** for an entry that names no
declared effect. One generic walk over `SyntaxKind::EffectClause`, so all four
row positions (`fn`, actor slot, trait method, effect operation) are covered by
construction rather than by a visitor per form.

That is *denotation only*. Whether a row matches the effects a body actually
incurs is the effect graph's job and the graph is not built; do not read E0506
as "rows are checked". The cells hold the two apart —
`test_fn_row_names_an_undeclared_effect` (denotation, WORKS) versus
`effect_row_is_not_checked_yet` (under/over-declaration, still BROKEN).

### The actor provider form binds, and a stateful handler now dispatches

`actor X provides E { … }` parses and registers a provider (slice 3c-i,
2026-08-13) — before it, the parser knew `provides` only on a `mod` header and
stopped at the keyword, leaving the rest of the page unparsed. The clause
survives the §2a desugar on a side-table (`ck_load::desugar::ActorProvides`,
the channel `actor_names` and `mailboxes` already travel on), because the
desugared tree keeps no trace of the `actor` keyword; `ck_resolve`'s
`ProviderSource` carries those rows into the provider table, where both forms
meet one binding path.

A handler that reaches **no** actor state is emitted as a plain module-level
`fn` by the receiver analysis, and the provider table reads it like any provider
fn. A handler that reaches state becomes a `<X>Ops` trait method with a trailing
receiver — not a module item — so the desugar also emits a module-scope
FORWARDER for it (`ck_load::desugar::forward`), and the operation binds to that.
The forwarder resolves the provider instance before calling the handler, from
THREE compile-time facts and no runtime search (owner rulings #37(b) / #38 /
#43 / #47): the root Supervisor's registry cell (a field of the program plex —
the Supervisor is an actor, so the boot places it like every declared
instance), the instance's own field in that plex, and the actor's position in
`Program.ck`'s roster. The registry read stays where it was and for what it is
— the LIVENESS truth, so a send after a kill still raises `Registry::Gone`;
what stopped being a runtime question is only WHERE.

So the call surface is NOT narrower than a module provider's. The forwarder
takes the operation's own parameters and nothing else, and a free `fn` (`fn
main` included) calls a stateful operation exactly as an actor body does — not
because ambient state returned, but because it sends to a declared instance
whose location derives from the program's own text. Read the cells:
`an_actor_provides_an_effect` · `a_provider_module_cannot_hold_state` ·
`a_stateful_provider_operation_dispatches_from_an_actor` ·
`a_stateful_provider_operation_dispatches_from_a_free_fn` ·
`check_and_run_agree_on_a_missing_provider`.

`ckc check` runs provider DI, so a provider that cannot resolve is refused
there and not only at build — see below.

### `Assert` is declared in the stdlib, not in the compiler

`tests/corpus/stdlib/Assert.ck` declares `effect Assert` as ordinary source.
`ck_resolve` used to pre-register it as a built-in ahead of every closure, so
`Assert::*` resolved in a program that declared nothing and an app `effect
Assert` collided with a *carve-out*; that machinery is deleted (slice 3a,
2026-08-13) and the collision is now the plain E0501 uniqueness rule. The
compiler finds the operations by name exactly once, at the driver seam
(`ck_driver::compile::assert_ops`) — the `arena.rs` / `testfloor.rs` idiom;
neither `ck_lower` nor `ck_codegen` spells `"Assert"`.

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
mandatory-`test`-block law at the declaration.
`test_fn_row_names_an_undeclared_effect` ·
`test_fn_row_names_the_assert_effect` ·
`an_app_cannot_redeclare_the_assert_effect` pin the denotation half and the
`Assert` declaration. `check_and_run_agree_on_a_missing_provider` pins provider
resolution at the check stage, and the stateful-provider call surface is pinned
by `a_stateful_provider_operation_dispatches_from_an_actor` plus its four
refusals (`a_stateful_provider_operation_needs_a_receiver` ·
`a_stateful_provider_needs_a_declared_instance` ·
`a_stateful_provider_with_two_instances_is_a_tie` ·
`a_transient_stateful_provider_cannot_service`). Probe before asserting, and the
probe becomes a cell.

There is a **deliberate planted defect** in `tests/corpus/greeter/Main.ck`: a
`spawn` that over-declares `effect Log`, left there specifically to trip the
over-declaration check when it lands. Do not clean it up.
— `docs/effect-rows.md:49-63`

---

## Open (owner)

- Higher-order effect polymorphism — a callee's row being generic over its
  callback's effects — is unsolved and deferred to the effect-graph stage.
  `docs/effect-rows.md:44-47`
- Full operation contracts for `Net`, `Rand` and `Proc` are part of the pending
  stdlib design pass; `Async`'s design is open entirely.
- Provider-versus-contract signature coherence checking is designed and
  deferred.
- Provider value injection, the config error-code range, the `CK_ENV` CLI
  mechanism and the value-typing surface are all pending in the configuration
  layer.
- **The `Alloc<Ctx>` marker effect needs a ruling.** It is named above as a
  marker effect and as a member of the always-permitted capability set, which
  reads as "any fn may touch memory acquisition". Under the MANDATORY RULE and
  #17 nothing acquires memory while the program runs: the single reservation is
  taken when the application starts, at one unit boundary
  ([floor.md](floor.md), [sizes.md](sizes.md)), so a per-fn `Alloc` row has no
  run-time referent. Whether the effect survives as the *boot-time* reservation
  marker, narrows to `Bootstrap.ck`, or is deleted outright is unruled —
  recorded, not resolved.
