# T1 — `# tests` evaluation + trap core

| | |
|---|---|
| **Phase** | The evaluator — turn the snapshot harness into a `test fn` runner |
| **Status** | ⬜ not started, design locked |
| **Depends on** | — (first runner slice beyond the shipped snapshot harness) |
| **Co-lands with** | [R1 — executor core](../runtime/R1-executor-core.md) |
| **Front-end prerequisite** | name-resolution + type-check for the R1 subset (primitives, operators) extended to type a `test fn` signature and its body's `Assert::*` / `Testing::trap` calls |
| **Global slice #** | assigned at landing (takes the number after R1's) |

The slice that makes a `# tests` block *run*. Until now the [harness](harness.md) renders snapshots; from here it evaluates `test fn`s through the [executor](../runtime/R1-executor-core.md) and reconciles what happens. It is the test-side image of R1: R1 is *"the smallest engine that can execute one `test fn` and emit a `MetaStream` the harness can assert on"* — T1 is that harness.

## Goal

Evaluate a `# tests` block end-to-end for the R1 subset:

- the [evaluation loop](harness.md#the-evaluation-loop) — parse the test module, for each `test fn` compute its DI surface, bind, evaluate the body through R1;
- [auto-DI](auto-di.md) of the artifacts available at R1: `Source`, `Tokens`, `Cst`, `Ast`, `Diagnostics`, and the freshly-real `MetaStream`;
- the [trap-reconciliation engine](trap-and-observe.md#the-reconciliation-engine) — the live trap list, the matching algorithm, the four locked rules — built as pure Rust logic and wired to R1's failure-notification hook;
- the [`Testing` effect binding](trap-and-observe.md#the-testing-effect-is-runner-provided), runner-provided and special-cased in test scope alongside R1's ambient `Assert` / `Meta`;
- the [soft-assert harvester](trap-and-observe.md#harvesting-soft-asserts) reading `AssertEvaluated` off the stream;
- `TestStarted` / `TestPassed` / `TestFailed` emission — the seed of the [failure report](failure-report.md).

At R1 the only trappable failure is the [`AssertViolation`](../../assert.md) a failing `Assert::guard` raises; the only harvested failure is a failed soft assert. That is exactly enough to close the loop for a pure test.

## Gating fixture

A `# tests` block in which: `Assert::check(1 + 1 == 2, "arithmetic holds")` passes and the stream is clean; a `trap<AssertViolation>(…)` reconciles a deliberately-failing `Assert::guard`; and an *un*-trapped failing `guard` fails the suite via the exhaustiveness rule.

## Scope

- **In:** the evaluator loop; the `Testing` binding; the trap engine + matching algorithm + exhaustiveness; the soft-assert harvester; `TestStarted/Passed/Failed`; auto-DI for the R1-available artifacts.
- **Out:** diagnostic traps as a category ([T2](T2-diagnostic-traps-and-migration.md)); unhappy + raise traps ([T3](T3-unhappy-and-raise-traps.md)); mocked effects ([T4](T4-mocked-effect-inspection.md)); runtime/memory inspection ([T5](T5-runtime-and-memory-inspection.md)); the rich failure-report schema ([failure-report.md](failure-report.md)).

## Blocked on

Nothing beyond R1 itself. R1 (test fn execution, order 6) is gated only on the front-end ([runtime/README · Phase A](../runtime/README.md#phase-a--the-smallest-semantic-vertical-orders-56)); T1 co-lands with it. The trap engine's pure logic is buildable and unit-testable *ahead* of R1 against synthetic failures, then wired to R1's hook in the co-landing PR.

## Open questions / to refine

- The `AssertEvaluated` / `TestFailed` field shapes are still being [finalized in meta-substrate.md](../../meta-substrate.md#the-closed-metaevent-sum-type); the harvester binds to them when they settle.
- The minimal `TestFailed` payload here is the seed the [failure report](failure-report.md) grows from; the rich schema is a later slice.
