# Test fn execution (compiled)

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The **Supervisor is the root actor** (not a `run` protocol/mechanism), the **Mailbox is the floor ring**, and the boot entry belongs in `Bootstrap.ck` **source** (a driver-hand-synthesized Floor-IR entry is drift). Read any "the floor library is `ck_rt`", "links against `ck_rt`", or `ck_rt_*`-as-live-floor below (e.g. `ck_rt::assert::ck_rt_assert_check` / `ck_rt_run_test`) as the CkLang floor over raw syscalls (host-side wire decoding now lives in `ck_wire`). Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

| | |
|---|---|
| **Phase** | A — the smallest semantic vertical (orders 5–6) |
| **Order** | 6 |
| **Status** | 🟡 **landed — soft-assert subset (slice P2.1, 2026-07-01)**. `test fn` bodies compile, run in the container, and emit soft-`Assert` observations a harness reconciles; a failing soft assert is non-fatal (the test runs to completion). See "What landed (P2.1)" below. Still ⬜: `Assert::guard` (fatal narrowing, R5-adjacent), the `equal` operand diff payload, and non-literal operands (records / collections / `String ==`). The prior tree-walker landing in commit `c1fd68d` is **retired** per [[project_cranelift_container_runtime]] — see "What was retired" below. |
| **Depends on** | [Substrate & supervisor](substrate-and-supervisor.md) (order 5); [F1](../lowering/F1-floor-ir-scaffold.md) + [F2](../lowering/F2-cranelift-backend.md) (lowering produces the binary); [F3](F3-container-scaffold.md) (binary runs in the container); [F4](F4-meta-stream-wire.md) (`emit_meta_event` exists) |
| **Front-end prerequisite** | name-resolution + TY2 typing for primitives, ops, and ambient `Assert::*` |
| **Landed-mechanics doc** | `04-the-floor.md` (substrate + test fn execution together) |

The smallest test-running vertical, now realized as a **compiled binary running in the [`ck` container](F3-container-scaffold.md)**: the lowering walks a `test fn` body and emits Cranelift IR for it; the floor library's substrate spawns the test actor; the body calls `Assert::*` which lowers to floor-library calls that `emit_meta_event` (F4); the host harness streams those events and reconciles `Trap` expectations.

## Goal

Compile a `test fn` body that calls `Assert::check(1 + 1 == 2, "arithmetic holds")` to a real binary, ship it via [F3](F3-container-scaffold.md), run it in the container, observe the meta stream through F4's wire, and reconcile the harness's `Trap` expectations against the observed events.

The `Assert::*` ops are **ambient** ([assert.md](../../assert.md#ambient-and-signature-invisible)) — no effect row, no per-call DI — so the lowering special-cases them, emitting direct calls to the floor library's `assert_check`, `assert_equal`, `assert_guard` primitives. These primitives `emit_meta_event(AssertEvaluated { ... })` per the meta-stream protocol; `guard` failure unwinds the actor's stack via `Panic::raise(AssertViolation)` (using the unwind machinery introduced piecewise in R5 — at this order the floor implements the `assert_guard` primitive directly without depending on user `defer` / `catch`, since order 6 has no `defer`/`catch` yet).

This slice covers the **assert observation** axis of the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis); the **happy** path is the default; **unhappy** (typed errors) lands at order 9, **raise** lands at order 10.

## What landed (P2.1)

The soft-assert subset of this slice is live end to end:

- **Discovery + lowering.** `ckc test <dir>` loads the project closure, finds
  every top-level `test fn` in the app-owned modules
  (`ck_driver::compile::compile_tests_object` → `test_compile.rs`), lowers each
  body (reusing the S1 user-fn machinery), and emits **one** binary whose `main`
  runs each test (`ck_codegen::emit_tests_object`).
- **Floor `Assert` primitive.** `Assert::check(pred, hint)` lowers to the floor
  leaf `ck_rt::assert::ck_rt_assert_check`, which emits one `AssertEvaluated`
  carrying the **real evaluated boolean**, the predicate source text, the hint,
  and the call site — then **returns** (non-fatal). `Assert::equal(a, b, hint)`
  is codegen sugar: it emits `a == b` (Int `==` → Cranelift `icmp eq`) and calls
  the same `check` leaf. `Assert::*` is recognized by its built-in `OpId`
  (ambient — no provider dispatch), threaded down as `codegen::AssertOps`.
- **Test lifecycle.** `ck_rt::assert::ck_rt_run_test(name, behavior)` wraps one
  test: emit `TestStarted`, install the actor arena, run the body (asserts emit +
  record failures in a thread-local), then emit `TestPassed` (no failure) or
  `TestFailed` (the collected `FailedAssert`s) and reclaim the arena. It returns
  `1` for a failed test, so the binary exits non-zero for a failed suite.
- **Harness reconciliation.** `ck_driver::harness::reconcile` reads the meta
  stream back into a per-test pass/fail report; `ckc test` prints it and exits
  non-zero if any test failed.
- **Gate.** `tests/corpus/soft_asserts` (a passing `Assert::equal(1, 1, …)` and a
  failing `Assert::equal(1, 2, …)`), run by the Docker-gated
  `crates/ck_driver/tests/soft_assert_run.rs`.

## Gating fixture

A failing `Assert::guard` fires `trap<AssertViolation>` (host reads `AssertEvaluated { kind: Guard, passed: false, ... }` and a subsequent `ActorDespawned { reason: AssertViolation }` from the meta-stream file); a failing soft assert emits a failed `AssertEvaluated` while the test continues to its natural end; a passing assert yields a clean stream with the lifecycle pair only.

The R1-era `tests/corpus/assertions/Main.ck` corpus (three test fns: `arithmetic_holds`, `comparison_fails`, `guard_violation_aborts`) re-runs unchanged under the new engine — the fixtures and harness contract were already locked at the test-suite layer, the engine swap is invisible to them.

## Front-end prerequisite

Name-resolution and TY2-level typing for the operator + assert frame. The lowering ([F1](../lowering/F1-floor-ir-scaffold.md), grown to cover BinaryOp/UnaryOp arithmetic + the ambient `Assert::*` op resolution) produces Floor IR for the body; F2's Cranelift backend emits the object file. No bindings, no control flow, no calls beyond `Assert::*` — those widen in R2–R5.

## Scope

- **In:** Floor IR lowering and Cranelift emit for: literal eval, arithmetic / comparison ops, prefix `-`, ambient `Assert::*` (soft + `guard`) — these lower to direct floor-library function calls; the floor library gains `assert_check` / `assert_equal` / `assert_guard` primitives that emit `AssertEvaluated`; test-lifecycle emission (`TestStarted` / `TestPassed` / `TestFailed`) at test actor spawn / despawn; the harness's `Trap::AssertViolation` / `Trap::SoftAssertFailure` reconciliation reading from F4's wire.
- **Out:** logical `&&` / `||` (parser still gates `and` / `or` on E0047 — lands when the parser commits); bindings, control flow, calls beyond `Assert::*` (R2); typed errors / `defer` / `catch` (R4); `Panic::raise` for user code (R5; the floor's internal `assert_guard` unwind path is implemented for this slice as a stub — full unwind machinery lands at R5).
- **Out:** the entire tree-walker (`ck_eval`) — retired with this slice.

## What was retired (the prior tree-walker landing, commit `c1fd68d`)

The tree-walker `ck_eval` crate, the `run_test_body` walker, the in-Rust-process `ActorCtx::emit` seam, and the REPL's `run <test>` command all landed in `c1fd68d` and were retired by the 2026-05-28 reframe ([[project_cranelift_container_runtime]]). What **stays** from that landing is the *contract*:

- `ck_hir::ExprKind::BinaryOp` / `UnaryOp` + `BinOp` / `UnOp` enums (HIR widening — the lowering reads these).
- The ambient `Assert` built-in registration in `ck_resolve::collect_project_effects` (`BuiltinAssert` carries the `EffectId` + the `check`/`equal`/`guard` `OpId`s; user `effect Assert` fires E0501).
- The `MetaEvent` variants for `AssertEvaluated`, `TestStarted`, `TestPassed`, `TestFailed` + `AssertKind` + `FailedAssert` (canonical in `docs/meta-substrate.md`).
- The `tests/corpus/assertions/Main.ck` test corpus — runs unchanged under the new engine.
- `ck_cktest::traps::reconcile_traps` — the matching logic, reading from F4's wire instead of an in-process channel.

What's *removed*:

- The `ck_eval` crate.
- The `run_test_body` walker and `Value` enum.
- The in-process `ActorCtx::emit` channel.
- The REPL `run <test>` command (no REPL under the new model — `ck test main.ck` runs the test as a compiled binary in the container).
- The `ck_driver::app::run_test` in-process entry — superseded by F3's container-exec path.

## Blocked on

Nothing on design. Order-prerequisites are F1–F4 + order 5 (substrate). The Floor IR + Cranelift widening for the order-6 frame is the smallest the lowering allows; the floor library's assert primitives are 3 short functions.

## Locked stance

- **`Assert::*` lowers to direct floor-library calls.** No effect dispatch, no DI. `Assert::*` is ambient ([[project_assert_meta_model]]); the lowering knows its `OpId`s from the `BuiltinAssert` registration and emits direct `call` instructions into `ck_rt`'s assert primitives.
- **The harness reads from F4's wire.** No in-process channel between the test body and the harness; everything flows through `/work/meta.stream`.
- **The test corpus is the engine-swap regression test.** The R1-era `Main.ck` corpus runs unchanged under the new engine; if any event shape differs, the engine swap broke contract.

## Open

- **Logical `&&` / `||`.** Parser gates them on E0047. Once committed, the lowering grows `BinOp::And` / `Or` with short-circuit lowering (jump on false / true to skip the right operand). This is a one-line lowering addition per op.
- **Actor `test` slot.** The order-6 frame runs top-level `test fn`s. Running an actor's `test { … }` slot needs the per-actor body-id map analogous to `ResolvedModule::bodies_by_fn`; defer to whichever later slice lands actor-decl execution alongside.
- **`# tests` block evaluation.** The cktest harness still uses `# expected:` snapshots; the post-self-hosting bridge that evaluates `# tests` source as CkLang is independent of this slice and lands separately on the harness axis.
