# T4 — Mocked-effect inspection

| | |
|---|---|
| **Phase** | The evaluator — first effectful tests, first corpus apps |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [T1](T1-tests-eval-and-trap-core.md) |
| **Co-lands with** | [R6 — mocked effects](../runtime/R6-mocked-effects.md) |
| **Front-end prerequisite** | effect-row typing + provider/mock resolution for `test {}` blocks (effect dispatch + auto-DI, per R6) |
| **Global slice #** | assigned at landing |

The slice that wires effect mocks into the runner — and the slice at which the [corpus](../../../tests/corpus/README.md) apps first run.

## Goal

- [Auto-DI of effect mocks](auto-di.md#binding-effect-mocks) by parameter type: `test fn f(l: Log, f: File)` injects a fresh instance of each effect's bundled [`test {}` mock](../../effects.md#mocks-as-parameters). Co-lands with [R6](../runtime/R6-mocked-effects.md), which lands effect dispatch + provider auto-DI and wires `test {}` mocks as synchronous-local providers.
- **State inspection by direct field read** — `l.entries[0].message`. **Seeding is automatic** — `seed fn`s declared on the mock run first, before the test body, per the precedence-marker rule ([effects.md](../../effects.md#mocks-as-parameters)). No getters, no setup ceremony, no `.seed.X` accessor (locked 2026-05-28 — `seed` is a hard keyword reserved for the declaration modifier).
- `EffectCalled` / `EffectReturned` observable on the stream, so a test can assert the *sequence* of effect calls against the function's effect row, not just the mock's final state.
- The [`Meta` mock](auto-di.md#the-meta-effect-mock-vs-real-stream) (`m: Meta`) — a fresh in-memory meta-supervisor — distinct from the integration `MetaStream`.

## Gating fixture

The [greeter corpus](../../../tests/corpus_test_run/greeter/Main.ck) test runs and passes:

```
test fn greet_uses_the_name(l: Log) {
  greet("Vincent")
  Assert::equal(l.entries[0].message, "Hi, Vincent", "greets the given name")
  Assert::equal(l.entries[0].level, LogLevel::Info, "greeting is logged at Info level")
}
```

`Log` resolves to its bundled mock implicitly (a test ignores `config.dev.ck`), the mock records each line, and inspection reads `l.entries` directly.

## Reaches the corpus

This is the slice where corpus apps become testable through the harness ([README · reaching the corpus](README.md#reaching-the-corpus)):

- **greeter** — consumes the stdlib `Log` effect; the gating fixture above.
- **todo** — *authors* a domain effect (`TaskStore`) and wires providers; same mocked-effect machinery, exercising a user-declared effect's mock rather than a stdlib one.

A corpus app is loaded through the [same page-VFS](harness.md#corpus-apps-are-loaded-through-the-same-vfs) as a fixture; only provider resolution differs, and tests resolve to mocks regardless of `config.*.ck`.

## Scope

- **In:** mock auto-DI; direct-state inspection; `.seed`; `EffectCalled/Returned` observation; the `Meta` mock; greeter + todo running.
- **Out:** the floor — concurrency, message-passing, actor lifecycle ([T5](T5-runtime-and-memory-inspection.md), co-landing with [R8](../runtime/R8-the-floor.md)); the `route` corpus app, which spans multiple actors and waits on the floor.

## Blocked on

R6. R6's *mechanism* is design-locked (DI per [effects.md](../../effects.md), mock blocks parsed in slice 27); fixtures for the **standard** effects wait on their contracts ([standard effect contracts](../../effects.md)), but user-defined effects (todo's `TaskStore`) need nothing further. So greeter (stdlib `Log`, contract locked in [effect_log.md](../../stdlib/effect_log.md)) and todo (user effect) are both reachable here.

## Open questions / to refine

- Custom mocks via a [derived effect](../../effects.md#custom-mocks) (`effect ExtraTestLog with Log { test { … } }`) — the binder treats it as any other effect type, but the `with`-override resolution wants a fixture.
- The corpus apps are also the regression surface for [effect-row](../../effects.md#resolving-an-effect-to-a-provider) diagnostics: a `test fn` over a corpus app should pin that its callee-driven effect resolution stays correct, so that any drift in the effect row surfaces as the diagnostic it should — the test runner is where that check runs.
