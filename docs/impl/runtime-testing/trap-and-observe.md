# Trap and observe — the two failure surfaces

A CkLang test accounts for failure two different ways, and the runner must keep them distinct because the language keeps them distinct. This doc specifies the trap-reconciliation engine and the soft-assert harvester — the runner's read of the [`Testing::trap` contract](../../compiler-level-testing.md#the-testingtrap-operation--exhaustive-failure-verification) and the [assert model](../../assert.md).

## The split: raise-transport vs. stream-observed

The [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) routes failures down two transports, and each has its own verification surface:

| Failure | Transport | Verified by | Why |
|---|---|---|---|
| Unhappy (typed error, **returned**) | the value-return path | `trap<UserError>` | an accountable failure returns as data |
| Guard violation (`Assert::guard`) | the **raise** path | `trap<AssertViolation>` | `guard` is the one assert that raises |
| Raise (`Panic::raise`) | the **raise** path | `trap<_>` (wildcard) or `trap<SpecificError>` | `Panic::raise(payload, hint)` breaks the stack |
| Compile diagnostic | produced by the front-end | `trap<Diagnostic>` | a fixture that should fail to compile |
| **Soft assert** (`Assert::check`/`equal`/…) | **none — non-fatal** | **harvested off the `MetaStream`** | a failed soft assert *continues* |

The first four ride a transport and are **trapped**. The fifth does not raise at all — it emits an [`AssertEvaluated`](../../meta-substrate.md#the-closed-metaevent-sum-type) and execution continues ([collect-all](../../assert.md#two-shapes-soft-observation-and-fatal-guard)). It is therefore **read off the stream**, never trapped. This split is locked by [compiler-level-testing.md](../../compiler-level-testing.md#what-trap-traps): *"Soft asserts are not trapped — they are read from the meta stream. Only the fatal `Assert::guard` rides the raise transport and is `trap`pable."*

The four trap categories light up across slices: guard violations at [T1](T1-tests-eval-and-trap-core.md), diagnostics at [T2](T2-diagnostic-traps-and-migration.md), unhappy + exception at [T3](T3-unhappy-and-exception-traps.md). Soft-assert harvesting lands with the first stream, at [T1](T1-tests-eval-and-trap-core.md).

## The `Testing` effect is runner-provided

`Testing` is an effect, but not a user-bound one. The runner provides its implementation, and it is bound **only inside a `test fn`'s scope** — production code cannot call `Testing::trap` ([compiler-level-testing.md](../../compiler-level-testing.md#surface)). Mechanically the runner treats it the way [R1 treats the ambient `Assert` / `Meta`](../runtime/R1-executor-core.md): a built-in operation the executor special-cases and routes to the runner, **not** a provider resolved through the general effect-DI machinery ([R6](../runtime/R6-mocked-effects.md)). So `Testing::trap` works from the very first slice that evaluates a `test fn` — it does not wait on effect dispatch.

A `Testing::trap<T>(pattern)` call **declares** an expected failure: it appends a pattern to the live trap list and returns immediately. It does not block, retry, or run the fixture — the fixture runs in the same `test fn` body, and the trap is reconciled against whatever fires.

## The reconciliation engine

The engine owns the **live trap list** for one `test fn` invocation and applies the [four locked rules](../../compiler-level-testing.md#rules-locked). It is **pure logic over a sequence of fired failures** — no executor state — so it is built and unit-tested in Rust against synthetic failures *before* the executor can feed it real ones, then wired to the executor at [T1](T1-tests-eval-and-trap-core.md).

**The four rules:**

1. **Order — any.** Failures may fire in any order; the engine never encodes an ordering coupling the runtime does not enforce. A test that needs an *order* invariant asserts it against the totally-ordered [`MetaStream`](runtime-inspection.md), not against the trap list.
2. **Multiplicity — exactly-once per declaration.** One `trap<E>` matches one failure. Three firings of `E` need three `trap<E>` declarations.
3. **Match depth — structured fields, optionally + message substring.** Matching is by typed payload fields — `trap<ParseError>(ParseError { found: "}", .. })` matches any `ParseError` with `found: "}"` regardless of other fields. The two-arg overload adds a substring check against the rendered hint, for the rare case where wording is the thing under test. Message UX may evolve freely without breaking tests.
4. **Exhaustiveness — strict.** At end-of-test, an un-consumed trap fails the test (the expected failure never fired); during the test, an un-trapped failure fails the test (an unexpected failure fired). Together they force a test to account for **every** failure path it touches.

**The matching algorithm** (the only rule the engine needs to be deterministic in an any-order world). When a failure fires:

1. scan the live trap list in **declared order**;
2. the first trap whose payload pattern matches (and whose optional message substring matches the rendered hint) is **consumed** — removed from the live list;
3. if none matches, fail immediately with `UntrappedFailure { actual, remaining_traps }`.

At end-of-test, any trap still on the live list fails with an un-consumed-trap diagnostic.

## The executor → engine hook

The executor raises and returns failures; the engine reconciles them. The seam is a single **failure-notification hook**: each time the executor takes a raise-transport step (a `guard` raise, a `panic`, a returned typed error reaching the test boundary) it notifies the engine with the typed payload. Compile diagnostics are fed the same way — the front-end's accumulated `Diagnostics` are replayed through the hook as the fourth category. This is exactly the *"`trap` reconciliation wired to the harness"* that [R1](../runtime/R1-executor-core.md) commits to landing; "the harness" is this engine.

The hook is uniform across categories ([compiler-level-testing.md](../../compiler-level-testing.md#what-trap-traps): *"The framework intercepts each raise-transport category uniformly"*). The engine does not know or care which category a failure came from beyond its type — that is what lets one matching algorithm serve all four.

## Harvesting soft asserts

Soft asserts never reach the trap engine. After a `test fn` body finishes, the runner scans the invocation's `MetaStream` for `AssertEvaluated` events:

- **passing** asserts (`passed: true`) confirm invariants — informative, especially [under stress](../../meta-substrate.md#what-each-variant-gives-the-ai) where many firings are expected and *healthy*;
- **failing** soft asserts (`passed: false, kind: Soft`) are collected into the list that becomes [`TestFailed.failed_asserts`](../../meta-substrate.md#the-closed-metaevent-sum-type) — a test fails with **the list** of failed observations, not a single payload, because soft asserts are collect-all.

A failing `Assert::guard` is the crossover case: it emits an `AssertEvaluated { kind: Guard, passed: false }` **and** raises an `AssertViolation`. The harvester sees the observation; the trap engine sees the raise. A test expecting it declares `trap<AssertViolation>(…)`; the raise is consumed and the run is clean. An *un*-expected guard failure is caught by the trap engine's exhaustiveness rule (un-trapped failure), not by the harvester — so the two surfaces together leave no failure unaccounted for.

> **The exact field shapes** of `AssertEvaluated` and `TestFailed` are still being finalized in [meta-substrate.md](../../meta-substrate.md#the-closed-metaevent-sum-type); the *intent* — soft = harvested list, guard = harvested-and-raised — is locked. The runner's harvester is written against the intent and binds to the field shapes when they settle.

## Why both surfaces, not one

It would be simpler to make everything trap, or make everything a stream observation. The language refuses both, and the runner follows: a soft assert that *raised* would break collect-all (you would lose every assertion after the first failure in a test), and a `guard` that only *emitted* would not abandon the broken continuation it exists to abandon. The runner's two-surface design is the direct image of [non-fatal-is-not-non-blocking](../../assert.md#two-shapes-soft-observation-and-fatal-guard): non-fatal asserts still *block the suite* (via the harvester), they just do not *abandon the test*.
