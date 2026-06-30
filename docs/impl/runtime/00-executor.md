# Executor — landed mechanics (RETIRED)

> **⚠️ This document describes the tree-walker `ck_eval` engine that landed
> in commit `c1fd68d` and was retired by the 2026-05-28 reframe to
> Cranelift + container ([[project_cranelift_container_runtime]]).**
>
> The CONTRACT this doc describes (`MetaEvent` shapes, assert observation
> path, harness trap reconciliation, fixture corpus) is preserved — those
> were locked at the test-suite layer and survive the engine swap. The
> ENGINE this doc describes (`ck_eval` crate, `run_test_body` walker,
> in-process `ActorCtx::emit` channel, REPL `run <test>` command) **has now
> been removed** (2026-06-30): the `ck_eval` crate is deleted and the driver
> carries no in-process evaluator, leaving a single execution path
> (lowering → Cranelift → run). This doc is kept only as a record of the
> retired mechanics.
>
> The replacement is described across [F1–F4](README.md#foundation--pipeline-scaffolding-orders-14)
> (lowering + container + meta-stream wire) plus the new
> [R1-executor-core.md](R1-executor-core.md) (test fn execution as a
> compiled binary in the container).
>
> This file is retained as a HISTORICAL record of what landed in `c1fd68d`,
> for reading the code at that commit. It is no longer load-bearing for
> the design.

---

# Executor — landed mechanics (order 2, R1) — historical record

> Per-phase mechanics doc. The refinable per-slice spec is
> [R1-executor-core.md](R1-executor-core.md); this file is the **cross-cutting
> reference** for what landed when phase B's first slice did, what the
> reader-of-the-code is looking at, and where each piece lives.

## The cast

Order 2 widens the [order-1 substrate](substrate-and-supervisor.md) so an
actor's behavior can *evaluate* a `test fn` body — not just terminate
trivially. Five crates collaborate; the data flow is one direction only.

```
ck_hir      (BinaryOp / UnaryOp + the rest of the owned expression HIR)
   │
ck_resolve  (lowers BinaryExpr / UnaryExpr; pre-registers built-in Assert)
   │
ck_eval     (tree-walks ck_hir::Body; emits AssertEvaluated + test events)
   │
ck_rt       (ActorCtx::emit pushes events onto MetaStream)
   │
ck_cktest   (reconcile_traps(traps, events) over the recorded stream)
```

`ck_driver` orchestrates: `ck --interactive`'s `run <test>` looks the test
fn up by name in the loaded module, lowers its body, and hands an
evaluator-driven closure to `Runtime::spawn`.

## The contract slice 2 honors

The R1 spec ([R1-executor-core.md](R1-executor-core.md)) is the per-slice
contract; this section names *which file* makes each contract item real, in
the order the cascade reads.

| Contract item | Where it lives |
|---|---|
| Lower `BinaryExpr` → `ExprKind::BinaryOp` | `ck_resolve::lower::lower_binary` |
| Lower `UnaryExpr` → `ExprKind::UnaryOp` | `ck_resolve::lower::lower_unary` |
| Pre-register `Assert` as a built-in effect (handles for `check` / `equal` / `guard`) | `ck_resolve::effects::ProjectEffectTable::register_builtin_assert`, called from `collect_project_effects` before any user closure walk |
| Recognize `Assert::*` call sites at runtime | `ck_eval::Walker::eval_call`, matching against `BuiltinAssert::{check,equal,guard}` by `OpId` equality |
| Emit `MetaEvent::AssertEvaluated` (pass *and* fail, soft *and* guard) | `ck_eval::Walker::observe_assert`, routed through `ck_rt::ActorCtx::emit` |
| Raise `AssertViolation` on a failing `guard` | `ck_eval::Walker::eval_assert_guard` returns `Err(Aborted::AssertViolation(...))`; the body unwinds — the Panic transport at R1 (no `defer` / `catch` frames yet) |
| Emit `TestStarted` / `TestPassed` / `TestFailed` around a body | `ck_eval::run_test_body` |
| Read the `MetaStream` for trap reconciliation | `ck_cktest::traps::reconcile_traps`, walking `MetaEvent::TestFailed::failed` |

The two halves of the R1 gating fixture — `trap<AssertViolation>` fires on a
guard failure, a passing assert yields a clean stream — are exercised by
`crates/ck_driver/tests/corpus.rs::r1_gating_fixture_trap_on_assertviolation_reconciles_clean`
and `r1_passing_test_reconciles_with_no_traps_and_no_failures`.

## How a test fn becomes a meta stream

The end-to-end path for `ckc run <test>` (and the non-interactive
`ck_driver::app::run_test`):

1. **Load.** `ck_driver::load::load_program` runs the full front-end on the
   `.ck` file: lex → parse → `collect_project_effects` (which pre-registers
   `Assert`) → `link_project` → `resolve_module_bodies` (which now populates
   `ResolvedModule::bodies_by_fn`). The result — `LoadedProgram` — keeps the
   parse tree, the resolved bodies, the interner, the module table, the
   source text, and the `BuiltinAssert` handles.
2. **Lookup.** `ck_driver::app::run_test_fn` interns the requested name,
   queries the module's `ModuleScope`, and refuses anything that is not a
   `FnId` with `FnKind::Test`.
3. **Lower.** `find_fn_body_node` walks the AST to find the `test fn`'s body
   block; `ck_resolve::lower_body` projects it into an owned `ck_hir::Body`
   against the matching `ResolvedBody` from `bodies_by_fn`.
4. **Spawn.** The lowered body, source text, and `BuiltinAssert` are moved
   into a `Box<dyn FnOnce(&mut ActorCtx)>`. `Runtime::spawn` allocates a
   child actor, emits `ActorSpawned`, runs the closure, then `ActorDespawned`.
5. **Walk.** Inside the closure, `ck_eval::run_test_body` emits `TestStarted`,
   walks the body via the recursive `Walker::eval`, and emits `TestPassed`
   or `TestFailed { failed }` on completion.
6. **Reconcile (test contexts).** Integration tests (or future cktest
   fixtures) call `ck_cktest::reconcile_traps(traps, events)` to assert that
   every declared `trap<T>` consumed a failure and nothing slipped through.

## The walker, in one paragraph

`ck_eval::Walker` is a recursive tree-walker over `ck_hir::Body`. Every
expression evaluates to a `Value` (the closed Int / Float / Bool / Str /
Char / Unit sum) or returns `Err(Aborted::AssertViolation)` to abandon the
body. Literal values are recovered from the node's source span (the lowering
records *kind*, not value — see `ck_hir::Lit`); the walker trims leading
trivia because the parser wraps `Literal` nodes around any preceding
whitespace. Binary / unary operators dispatch through `apply_binary` /
inline arms; non-numeric or mismatched-shape operands coerce to `Value::Unit`
(R1 has no type checker to enforce shapes — TY3 / TY4 will). A `Call` whose
callee is a `Ref(Resolution::Op(id))` and whose `id` matches one of the
`BuiltinAssert` handles routes to the assert paths; everything else (regular
calls, refs to locals) is out of R1 scope — args are still walked for
embedded asserts, the result is `Value::Unit`.

## Things this slice deliberately did *not* do

These are the **deferrals** the R1 spec calls out, present here so a reader
of the code doesn't go hunting:

- **Bindings.** `let x = e;` evaluates `e` (for any embedded `Assert::*`)
  but does *not* record the binding. Refs to locals lower to
  `Resolution::Local(_)` but the walker returns `Value::Unit` rather than
  reaching into a binding table. R3 (R2-bindings-control-flow.md) lands the
  real machinery.
- **Control flow.** `if` / `match` / `while` / `for` lower to `Unsupported`;
  the walker evaluates to `Value::Unit`. R3 again.
- **General function calls.** Only `Assert::*` is recognized. Other `Call`s
  walk their arguments (for embedded observations) but ignore the callee.
  R4 (R3-calls-recursion.md) lands real application.
- **Effects beyond `Assert`.** No effect dispatch, no provider DI, no `Meta`
  effect surface. R7 (R6-mocked-effects.md) lands the dispatch + auto-DI
  mechanism; ambient `Meta` follows once `subscribe` / `emit` matter.
- **Failure-mode coverage past the assert axis.** Typed errors (`return` /
  `catch`) and `Panic::raise` payloads are R5 / R6 (R4-unhappy-path.md /
  R5-raise-path.md). The guard's unwind here is *modeled* as a `Result`
  return rather than a real `defer`-running unwind — same observation
  shape, simpler machinery.
- **Typing for `BinaryOp` / `UnaryOp`.** TY2 records `Ty::Unknown`. TY3 /
  TY4 will type numeric arms via trait dispatch and comparison arms as
  `Bool`.
- **Logical `&&` / `||`.** The parser still emits E0047 on `and` / `or`
  pending a precedence commit. Once that lands, `BinOp` grows `And` / `Or`
  and the walker grows the short-circuit arms.
- **Actor `test { … }` slot execution.** R1 runs top-level `test fn`s; an
  actor's bundled `test` slot lives in the same resolved-bodies arena but
  has no `FnId` to key on, so it needs a per-actor body-id map to be
  reachable from `run`. Deferred to the actor-execution slice.
- **`# tests` block evaluation.** The cktest harness still uses
  `# expected:` snapshots. Evaluating CkLang source inside `# tests` is the
  post-self-hosting bridge (see `docs/compiler-level-testing.md` ·
  Bootstrap).

## Where the test corpus lives

- **`tests/corpus/assertions/Main.ck`** — three top-level `test fn`s
  (`arithmetic_holds`, `comparison_fails`, `guard_violation_aborts`) that
  exercise the soft-pass, soft-fail, and guard-fail paths respectively.
- **`crates/ck_driver/tests/corpus.rs`** — the integration tests that load
  `assertions/Main.ck`, run each test fn, and assert against the recorded
  meta-stream + the trap reconciler's verdict.
- **`crates/ck_eval/src/lib.rs#[cfg(test)]`** — six unit tests that exercise
  the walker against synthetic source (lex / parse / lower / run), covering
  each arithmetic + comparison op, the Assert::check / equal / guard arms,
  and the "unsupported nodes don't panic" invariant.
