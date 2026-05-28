# T3 — Unhappy + raise traps

| | |
|---|---|
| **Phase** | The evaluator |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [T1](T1-tests-eval-and-trap-core.md) |
| **Co-lands with** | [R4 — unhappy path](../runtime/R4-unhappy-path.md), [R5 — raise path](../runtime/R5-raise-path.md) |
| **Front-end prerequisite** | error-row typing (R4) and the catastrophic-condition error types (R5) — landed in step with the runtime slices |
| **Global slice #** | assigned at landing |

The slice that completes the [program-substrate failure modes](../../principles.md#failure-modes-and-the-observation-axis) on the trap surface: the **returned typed error** (unhappy) and the **raised error** (`Panic::raise`). With T1's guard-violation and T2's diagnostic, all four trap categories are then live.

## Goal

- `trap<UserError>(…)` — a [returned typed error](../../errors.md) reaching the test boundary is fed through the [trap hook](trap-and-observe.md#the-executor--engine-hook) and matched by structured fields. Co-lands with [R4](../runtime/R4-unhappy-path.md), which lands typed error values, `return`, `catch`, `defer`, and error propagation.
- `trap<_>(…)` — the wildcard, mirroring `catch(e: _)`: any raised error reaching the test boundary is trapped the same way. Use `trap<OutOfMemory>(…)` (or any specific error type) to trap that specific raised type. Co-lands with [R5](../runtime/R5-raise-path.md), which lands `Panic::raise`, the raised payload, and stack unwinding with `defer` (OOM excluded — it needs the allocator, [R11](../runtime/R11-oom-panic-upcall.md)).
- Error-path observation off the stream: `DeferExecuted` (with its `raised` field) and `CatchInvoked` become assertable, so a test can confirm cleanup ran on the unhappy path, not just that the error was returned.

## Gating fixture

A `# tests` block where one test drives a function down its returned-error arm and `trap<UserError>(…)` reconciles it; another triggers a deliberate `Panic::raise` and `trap<_>(…)` reconciles it; and the stream shows a `DeferExecuted` on the error path, asserted with `Assert::any(meta.events, (e: MetaEvent) => e is DeferExecuted { .. }, "defer ran on the error path")`.

## Scope

- **In:** the `UserError` and `trap<_>` (any-raised) trap categories; error-path stream observations (`DeferExecuted`, `CatchInvoked`).
- **Out:** OOM-as-raise ([R11](../runtime/R11-oom-panic-upcall.md) / a later refinement of this slice); mocked-effect failures ([T4](T4-mocked-effect-inspection.md) — an effect mock that *returns* an error is inspected by matching the return value, not trapped); runtime/memory inspection ([T5](T5-runtime-and-memory-inspection.md)).

## Blocked on

R4 (unhappy path, order 9) and R5 (raise path, order 10). Both are gated only on the front-end ([runtime/README · Phase B](../runtime/README.md#phase-b--pure-behavior-orders-710)); this slice co-lands with them and needs nothing beyond the trap engine T1 already built.

## Open questions / to refine

- The boundary between a *returned* error reaching the test (trappable as `UserError`) and one the test under inspection deliberately `catch`es (observed as `CatchInvoked`, not trapped) — both are exercised, and the fixture should make the distinction legible.
- OOM is held back to [R11](../runtime/R11-oom-panic-upcall.md); a refinement of this slice adds `trap<OutOfMemory>` when the allocator can upcall it.
