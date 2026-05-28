# Auto-DI — binding artifacts and mocks to `test fn` parameters

A `test fn`'s parameter list *is* its configuration. The runner reads the list and injects what it names — a compiler artifact, or a fresh effect mock — with no annotation and no naming convention. This is the [auto-DI principle](../../compiler-level-testing.md#why-auto-di) the contract locks; this doc is the binding mechanics.

> **The same mechanism, two consumers.** Auto-DI is not a test-only feature bolted onto the runner. It is CkLang's [effect/provider DI](../../effects.md#resolving-an-effect-to-a-provider), of which the runner is a *consumer*. The compiler-test layer injects compiler artifacts; the user-program layer injects effect mocks; both are "resolve this parameter to the right value by its type." Once the language has DI, the test framework is [essentially free](../../compiler-level-testing.md#why-auto-di).

## Two kinds of injectable

| Kind | Examples | Where it comes from | Layer |
|---|---|---|---|
| **Compiler artifact** | `Tokens`, `Cst`, `Ast`, `Diagnostics`, `Resolved`, `TypedAst`, `EffectGraph`, `MetaStream`, `RuntimeState` | the pipeline run over the fixture's pages | compiler-internal / integration |
| **Effect mock** | `Log`, `File`, `Meta`, a user effect like `TaskStore` | the effect's bundled `test {}` block, instantiated fresh | user-program |

A single `test fn` may mix them: `test fn mixed(ast: Ast, meta: MetaStream, l: Log)` asks for two artifacts and one mock. The binder classifies each parameter by its type and routes it to the right source.

## The injectable artifact set

The runner offers exactly the artifacts a **landed** front-end / runtime slice produces — never a synthesized stand-in. This table is the runner's read of the [contract's DI surface](../../compiler-level-testing.md#the-di-surface); the "Offered when" column is the runner-side gate.

| Type | Stage | Offered when |
|---|---|---|
| `Source` | the page-VFS itself | shipped |
| `Tokens` | post-lex | shipped |
| `Cst` | post-parse, lossless | shipped |
| `Ast` | post-parse, projected | with AST projection |
| `Diagnostics` | accumulated across stages | shipped |
| `Resolved` | post-name-resolution | with the N-slices ([resolution/](../resolution/README.md)) |
| `TypedAst` | post-type-check | with the type checker (blocked on todo #6) |
| `EffectGraph` | post-effect-resolution | with the effect graph (blocked on todo #7) |
| `MetaStream` | post-interpret | with [R1](../runtime/R1-executor-core.md) — the first slice that produces a stream |
| `RuntimeState` | post-interpret | with the floor ([R8](../runtime/R8-the-floor.md)); actor kinds gated on todo #1 |

Two rules the binder enforces, both from the contract:

1. **A later stage implies the earlier stages succeeded.** Asking for `MetaStream` means lex/parse/resolve/type-check all ran. The binder runs the pipeline to the deepest stage any parameter names, once, and binds every parameter from that one run.
2. **A fixture that fails to reach the requested stage fails the test — with the diagnostics, not a partial artifact.** [compiler-level-testing.md](../../compiler-level-testing.md#the-di-surface): a test asking for `Ast` against a fixture that does not parse fails with the parse diagnostics; the runner does **not** silently inject a half-built AST. This is the [no-shortcuts rule](README.md#built-test-runner-first--and-the-runner-already-half-exists) as a binding invariant.

## Binding effect mocks

When a parameter's type is an **effect**, not an artifact, the binder injects a fresh instance of that effect's bundled [`test {}` mock](../../effects.md#mocks-as-parameters):

- **Fresh per invocation.** `(l: Log, f: File)` injects independent mocks; their `state` is fresh for every `test fn` call, so tests are [isolated by construction](../../effects.md#mocks-as-parameters). The runner allocates and tears down this state per invocation — and from [T5](T5-runtime-and-memory-inspection.md) on, that teardown is itself [observable on the stream](runtime-inspection.md#the-runner-observes-its-own-teardown).
- **Calls wire automatically.** Code under test that uses `effect Log` dispatches into the injected mock — no setup ceremony. This is effect dispatch + provider DI, which lands at [R6](../runtime/R6-mocked-effects.md); mocked-effect injection is therefore the [T4](T4-mocked-effect-inspection.md) slice.
- **Inspection reads state directly.** `l.entries[0].message` — there is no getter; you read the field ([effects.md](../../effects.md#mocks-as-parameters)). Derived inspection (a filter or count) is a plain `fn` in the mock's `test {}` block, not a `seed fn`.
- **Seeding is automatic.** A mock's `seed fn`s run **first**, before the test body, populating `state` (the precedence-marker rule — `seed` is a hard keyword, locked 2026-05-28; the earlier `.seed.X` accessor pattern was design drift). The test never calls a `seed fn` itself; to customize setup per-test-scenario, derive a mock variant via `with` (see next bullet).
- **Custom mocks are a derived effect**, not a provider binding: `effect ExtraTestLog with Log { test { … } }`, named in the signature as `(l: ExtraTestLog)`. The binder treats it as any other effect type.

### The `Meta` effect: mock vs. real stream

`Meta` is the one effect that is special on both sides, and the runner must keep them distinct:

- **`m: Meta`** — injects the [bundled `Meta` mock](../../meta-substrate.md#testing-the-substrate): a fresh in-memory meta-supervisor that records every `emit`. The test reads `m.events`, `m.events_of(kind)`, `m.subscriber_count(kind)`. Use this to test code that *itself* emits or subscribes to meta events.
- **`meta: MetaStream`** — injects the **integration artifact**: the stream the executor actually produced while running the `test fn`. This is the runtime-inspection surface ([runtime-inspection.md](runtime-inspection.md)) — `FnExited`, `EffectCalled`, `ArenaReclaimed`, … — and is how the runner itself harvests soft asserts.

They are different types serving different layers: `Meta` (the effect-and-its-mock) tests *meta-aware code*; `MetaStream` (the artifact) tests *what the run did*. A test may take both.

## How binding runs

For one `test fn` (`harness.md` step 4):

1. **Parse the signature.** Each parameter is `name: Type`.
2. **Classify** each `Type` — artifact, effect, or the special `Meta` / `MetaStream` pair. An unknown type is a resolution error in the test module, surfaced as a `Diagnostic` (and trappable, [T2](T2-diagnostic-traps-and-migration.md)).
3. **Compute the deepest artifact stage** named across all parameters; run the pipeline once to that depth over the fixture's pages.
4. **Materialize and bind**: artifacts from the single pipeline run; a fresh mock per effect parameter; the run's `MetaStream` for a `meta` parameter.
5. **Evaluate** the body with these bindings in scope ([trap-and-observe.md](trap-and-observe.md)).

The binder is pure plumbing over machinery the rest of the compiler owns — the pipeline (the front-end + [executor](../runtime/README.md)) and effect DI ([effects.md](../../effects.md)). It adds no semantics; it only *selects* which already-real values reach which parameter. That is why it can be specified now and built incrementally: each row of the artifact table lights up exactly when its producing slice lands.
