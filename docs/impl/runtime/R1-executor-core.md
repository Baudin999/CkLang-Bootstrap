# Executor core (eval in a behavior)

| | |
|---|---|
| **Phase** | B — the test actor (order 2): get tests running |
| **Order** | 2 |
| **Status** | ✅ landed on the `runtime` branch (not yet on master) |
| **Depends on** | [Substrate & supervisor](substrate-and-supervisor.md) (order 1) |
| **Front-end prerequisite** | name-resolution for primitives and operators (type-check deferred — see [README · bootstrap-branch note](README.md#the-ordering-is-forced)) |
| **Global slice #** | assigned at landing on master (see [README · integration](README.md#how-this-integrates-with-slicesmd)) |
| **Landed-mechanics doc** | [00-executor.md](00-executor.md) |

The second slice of the [floor-first cascade](README.md#the-slice-cascade): the substrate ([order 1](substrate-and-supervisor.md)) already spawns an actor and runs a trivial behavior; this slice makes that **behavior evaluate a `test fn`** and emit a [`MetaStream`](../../meta-substrate.md) the [test harness](../../compiler-level-testing.md) can assert on. This is the old executor-core content, now living *inside an actor's behavior* rather than as a standalone tree-walker. Every later slice widens what a behavior can execute.

## Goal

Tree-walk evaluation of literals, arithmetic / comparison / logical operators, and the ambient `Assert::*` ops (soft `check` / `equal` / … plus the fatal `guard`); a minimal `MetaStream` (test-lifecycle + `AssertEvaluated` events); and `trap` reconciliation wired to the harness. Deliberately the smallest vertical that can execute `Assert::check(1 + 1 == 2, "arithmetic holds")`, record that it ran, and turn "it ran" into "it passed / failed."

`Assert` is **ambient** ([assert.md](../../assert.md#ambient-and-signature-invisible)) — like `Meta`, it has no effect row and no per-call DI — so the executor special-cases `Assert::*` and routes it to a built-in observation path, the same way it already emits the minimal `MetaStream`. This precedes the general effect-dispatch + auto-DI machinery (R6); ambient `Assert`/`Meta` are not user-bound effects.

This slice already covers the **assert observation** (soft asserts + `guard`) of the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis); **happy** is the default path. The unhappy and raise program-substrate modes land in R4 and R5.

## Gating fixture

A failing `Assert::guard` fires `trap<AssertViolation>`; a failing soft assert emits a failed `AssertEvaluated` the harness reads off the stream; a passing assert yields a clean stream.

## Front-end prerequisite

Name-resolution and type-check admit primitives and operators only — no bindings, no control flow, no calls. The thinnest front-end widening of the cascade: the executor "only ever evaluates what the front-end can already produce typed HIR for."

## Scope

- **In:** literal eval; arithmetic / comparison / logical ops; the ambient `Assert::*` ops (soft + `guard`); the test-lifecycle + `AssertEvaluated` `MetaStream` events; `trap` reconciliation against the harness.
- **Out:** everything from R2 on — bindings, control flow, calls, the program-substrate failure modes (unhappy, raise).

## Blocked on

Nothing. Gated **only on the front-end** — none of todo items 1, 3, 7, or 9.1 touch it. Startable as soon as name-resolution and type-check produce HIR for primitives + operators.

## What landed (runtime branch)

- **HIR widening** — `ck_hir::ExprKind::BinaryOp { op, lhs, rhs }` + `BinOp` (arith / cmp) and `ExprKind::UnaryOp { op, operand }` + `UnOp` (prefix `-`). Logical `&&` / `||` deferred (the parser still gates the `and` / `or` keywords on E0047). `ck_resolve::lower` lowers `BinaryExpr` / `UnaryExpr` to those nodes.
- **Ambient `Assert` built-in** — `ck_resolve::collect_project_effects` pre-registers `Assert` as a built-in effect before walking the user closure; `BuiltinAssert` carries the `EffectId` + the `check` / `equal` / `guard` `OpId`s. A user `effect Assert` fires E0501 (the built-in is the first registration); the diagnostic's "first declared here" label points at a synthetic `BUILTIN_FILE` span.
- **MetaStream widening** (`ck_rt`) — added `AssertEvaluated { actor, kind, predicate, passed, hint, site }`, `TestStarted` / `TestPassed` / `TestFailed`, plus the supporting `AssertKind` + `FailedAssert` types. Mirrors the canonical shapes in `docs/meta-substrate.md`; `operands` / `narrowed` / `elapsed` fields deferred.
- **Tree-walker** — new `ck_eval` crate; `run_test_body(ctx, body, interner, src, builtin, name)` walks the lowered body, emits the lifecycle events through `ActorCtx::emit`, and routes `Assert::*` ops via `OpId` equality to the soft / guard observation paths. Guard failure returns `Err(Aborted::AssertViolation(...))` — the unwind transport at R1 (no `defer` / `catch` frames yet).
- **Runtime integration** — `ActorCtx` grew an `emit(MetaEvent)` seam; `Behavior` is still `Box<dyn FnOnce(&mut ActorCtx)>`. The REPL's `run <test>` command (and the non-interactive `ck_driver::app::run_test`) load a `.ck` file, look up a top-level `test fn`, lower its body, and pass an evaluator-driven closure to `Runtime::spawn`.
- **Trap reconciliation** — `ck_cktest::traps` provides `Trap` + `reconcile_traps(traps, events)`. R1 supports `Trap::AssertViolation` and `Trap::SoftAssertFailure`; later orders add the typed-error / raised-panic / diagnostic axes.
- **Corpus** — `tests/corpus/assertions/Main.ck` carries three test fns (`arithmetic_holds`, `comparison_fails`, `guard_violation_aborts`); integration tests in `crates/ck_driver/tests/corpus.rs` assert the meta-stream shape and the trap reconciler's verdict.

## Open questions / to refine

- **TY3 / TY4 typing for `BinaryOp` / `UnaryOp`.** TY2 records `Ty::Unknown` for both arms (the side-table stays total). Proper typing — numeric-trait dispatch, comparison returning `Bool`, eventual method-sugar interaction — lands with TY3 / TY4 / TY5.
- **Logical operators.** `&&` / `||` need the parser to commit a precedence for the `and` / `or` keywords; once that lands, this slice's `BinOp` gains `And` / `Or` and the walker gains short-circuit eval.
- **`# tests` block evaluation.** The cktest harness still uses `# expected:` snapshots; the post-self-hosting bridge that evaluates `# tests` source as CkLang is the next axis of the harness work.
- **Actor `test` slot.** R1 runs **top-level `test fn`s** (via `run <name>`). Running an actor's `test { … }` slot needs a per-actor body-id map analogous to `ResolvedModule::bodies_by_fn` — deferred to the actor-execution slice.
