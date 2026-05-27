# The failure report — load-bearing, and deliberately open

When a test fails, the runner emits a **structured failure report**. [compiler-level-testing.md](../../compiler-level-testing.md#failure-reports-as-the-load-bearing-surface) calls this *"the most important design question in the framework"* and states that the rest of the framework should be designed to feed it. It also states the schema is **not yet locked**. This doc holds that line: it specifies the runner's *responsibility* and the *locked principles*, and it does not invent the schema.

> Per the [design-before-implementation rule](../README.md#status): an impl doc may not commit to a question the design has not resolved. The failure-report schema is exactly such a question. This doc stops at the boundary and points at the open item.

## Why the report, not the assertion API, is load-bearing

The runner exists to close the AI's verify-and-adapt loop ([the context triangle](../../principles.md#the-context-triangle-header-test-meta)). A test that fails with `"expected X got Y"` is useless to an agent. A test that fails with a typed value carrying the fixture, the failing test, the artifact at each stage, the meta-stream replay up to divergence, and a field-level account of which traps fired vs. did not — *that* is what lets the AI form a hypothesis and patch. The report is the runner's output that the loop actually consumes; everything else (auto-DI, trap reconciliation, harvesting) exists to *populate* it.

## What is locked

The four principles from the contract are fixed, and the runner is built to satisfy them:

1. **Structured, not rendered.** The report is a typed value — likely a [`MetaEvent`](../../meta-substrate.md) variant — not a string. Human rendering and AI consumption are separate downstream concerns over the same value. `TestFailed { test_name, failed_asserts, elapsed }` is the seed of it.
2. **Layered.** A failure at a late stage carries the artifacts of the earlier stages up to the failure point, so the agent can correlate across the pipeline. The runner already retains every stage's artifact for [auto-DI](auto-di.md); the report reuses that retention.
3. **Replay-able.** The [meta stream](runtime-inspection.md) up to divergence is included verbatim; the agent can re-run the trace. For a recorded concurrent test this is the [R12](../runtime/R12-deterministic-replay.md) replay seed.
4. **Diff-aware.** A trap mismatch shows declared-vs-actual at the field level ([`UntrappedFailure { actual, remaining_traps }`](trap-and-observe.md#the-reconciliation-engine)), not "expected X got Y". A soft-assert failure shows the `operands` field-level diff the [assert model carries](../../meta-substrate.md#the-closed-metaevent-sum-type).

The runner's other components are designed to *feed* these: the [trap engine](trap-and-observe.md) produces the diff-aware trap account, the [harvester](trap-and-observe.md#harvesting-soft-asserts) produces the failed-assert list, the [inspection surface](runtime-inspection.md) produces the replay-able stream, and [auto-DI](auto-di.md) retains the layered artifacts.

## What is open

- **The exact report schema** — which `MetaEvent` variant(s), what fields, how the layered artifacts are attached, how a multi-test fixture's failures aggregate. Deferred to a later pass, co-designed with the [diagnostics doc (08)](../README.md) where the `Diagnostic` shape and the stage-block error-code scheme live.
- **Rendering** — the human-facing summary and the AI-facing wire form. Both consume the one report value; neither is the report. The wire format for serialized events is itself [v2 in meta-substrate.md](../../meta-substrate.md#whats-not-in-v1).

Until the schema lands, the runner emits the locked `TestStarted` / `TestPassed` / `TestFailed` events ([T1](T1-tests-eval-and-trap-core.md)) and accumulates the layered context behind them; the richer report is a *projection* added when its schema is designed, not a new data path. Designing it is itself a slice, taken when the diagnostics doc opens.
