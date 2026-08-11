# Runtime-testing implementation

The `docs/impl/runtime-testing/*` docs describe the **test runner** — the harness that drives a `.cktest` fixture (and, reaching outward, a [corpus](../../../tests/corpus/README.md) app) through the compiler and the [executor](../runtime/README.md), then reconciles what happened into pass / fail. It is the engine that makes the [compiler-level-testing.md](../../compiler-level-testing.md) **contract** real.

Three docs already exist around this one; this directory is the fourth corner and consumes the other three:

| Doc | Role | What it owns |
|---|---|---|
| [compiler-level-testing.md](../../compiler-level-testing.md) | **the contract** | fixture format, `Testing::trap` semantics, the auto-DI surface, the four validators — all **locked** |
| [runtime/](../runtime/README.md) | **the executor** | evaluates HIR, raises failures, emits the [`MetaStream`](../../meta-substrate.md) (R1–R12) |
| [memory-model/](../memory-model/README.md) | **the allocator** | arenas, buffers, reclamation, the allocation events the stream carries (M1–M7) |
| **runtime-testing/ (here)** | **the runner** | discovery, the page-VFS, auto-DI binding, the trap-reconciliation engine, soft-assert harvesting, **runtime/memory inspection**, the failure report, the validators, the CLI |

This directory does **not** restate the contract or re-specify the executor. It specifies the mechanics that sit between them: how a `test fn` gets its injected artifacts, how `Testing::trap` reconciles against real failures, how soft asserts are read off the meta stream, and — load-bearing — **how a test inspects the runtime, not just the code**.

## The load-bearing principle: testing is code and runtime together

A CkLang test asserts two kinds of thing, and the runner must serve both:

1. **What the code computed** — `greet("Vincent")` logged `"Hi, Vincent"` at `Info`. Read from a mock's state, or from a return value. This is the familiar half.
2. **What the runtime did** — the actor spawned, its arena was **reclaimed when it stopped**, the high-water mark stayed flat across messages (no leak), the buffer was `freeze`d exactly once, the message crossed the mailbox. This is **inspection**, not execution, and it is observed off the [meta stream](../../meta-substrate.md).

> **Testing is not only about code execution. It is also about inspection — and the two are one subject.** "Did `greet` produce the right string" and "did the test actor's memory get cleaned up when it stopped" are the *same* test asking the runtime to account for itself. A runner that can check the first but not the second is testing half the system. The meta stream is what makes the second half observable; [runtime-inspection.md](runtime-inspection.md) is its spec.

This is why the runner co-evolves with both the [executor](../runtime/README.md) **and** the [allocator](../memory-model/README.md): the program-substrate events (`FnExited`, `AssertEvaluated`, `EffectCalled`) come from the executor, and the memory events (`ArenaReclaimed`, `ArenaHighWater`, `BufferFrozen`) come from the allocator. Both flow through the one stream the runner asserts against.

## Built test-runner-first — and the runner already half-exists

The [runtime is built test-runner-first](../runtime/README.md#what-lives-here): the smallest executable vertical comes first and every later slice widens it. The runner is the *other side* of that methodology — and unlike the executor it has **already shipped in snapshot form**:

- [`ck_cktest`](../../../src/rust/crates/ck_cktest/src/lib.rs) parses a `.cktest` file into a **page-VFS**, a verbatim-preserved `# tests` block, and `# expected: tokens|cst|diagnostics` snapshot sections.
- [`ck_driver`'s conformance test](../../../src/rust/crates/ck_driver/tests/conformance.rs) walks `tests/`, runs lex → parse → resolve over every page, and asserts the rendered output matches the snapshots byte-for-byte (or rewrites them under `CK_BLESS=1`).

What does **not** yet exist is the half that *evaluates* the `# tests` block — auto-DI, the executor, `Testing::trap`, soft-assert harvesting, runtime inspection. Execution is the codegen path (lowering → Cranelift → object → run), which has not landed; there is no in-process tree-walker (the earlier `ck_eval` interpreter was retired so the project has a single execution path). The T-cascade below grows the runner from the shipped snapshot harness to a full evaluator that runs `# tests` and the corpus on top of that engine.

> **Update (slice P2.1, 2026-07-01):** the executor now *does* run `test fn`s.
> `ckc test <dir>` compiles a project's top-level `test fn`s to a container
> binary, runs them, and **harvests soft-assert observations off the meta
> stream** — `TestStarted` / `AssertEvaluated` / `TestPassed`\|`TestFailed`,
> reconciled by `ck_driver::harness` into a pass/fail report (a failing soft
> assert is non-fatal; the test runs to completion). This is the first
> executor-backed test runner and the R1 half T1 builds on. Still ⬜ for **T1**:
> the `.cktest` `# tests`-block evaluator specifically — auto-DI of front-end
> artifacts into `# tests` source, and the `Testing::trap` / `trap<…>`
> reconciliation engine (including `Assert::guard`). P2.1 harvests soft asserts
> from real corpus `test fn`s; T1 wires that harvesting into the `.cktest`
> surface with trap reconciliation.

**No shortcuts.** Each T-slice consumes the *real* artifacts a landed front-end / runtime / memory slice produces. A slice never injects a faked `MetaStream` or a stubbed arena to run ahead of the engine that produces it — the runner inspects what the runtime actually did, so it can only inspect what the runtime can already do. This is the same forcing rule the [executor obeys](../runtime/README.md#why-this-shape-2026-05-28-reframe), read from the test side: **the runner only ever asserts on what a landed slice can already produce.**

## Component architecture

The runner is built from these parts; each design doc owns one:

| Component | Doc | State |
|---|---|---|
| Fixture loader + page-VFS + snapshot comparator + bless | [harness.md](harness.md) | **shipped** ([`ck_cktest`](../../../src/rust/crates/ck_cktest/src/lib.rs)); evolves from rendering strings to materializing typed artifacts |
| Auto-DI binder — param type → compiler artifact / effect mock | [auto-di.md](auto-di.md) | new |
| `# tests` evaluator — drives the [executor](../runtime/README.md) over each `test fn` | [harness.md](harness.md) · [auto-di.md](auto-di.md) | new, gated on R1 |
| Trap-reconciliation engine + the `Testing` effect binding | [trap-and-observe.md](trap-and-observe.md) | new |
| Soft-assert harvester — reads failed `AssertEvaluated` off the stream | [trap-and-observe.md](trap-and-observe.md) | new |
| **Runtime & memory inspection surface** — the meta stream as the assertion target | [runtime-inspection.md](runtime-inspection.md) | new, the user-facing point |
| Failure report builder | [failure-report.md](failure-report.md) | **open** — schema deferred per the contract |
| Validators — assertion / mutation / fuzz / static-metric | [validators.md](validators.md) | assertion = T1; static-metric has a foothold already |
| CLI / discovery / parallelism / reporting | [harness.md](harness.md) | partial (a `#[test]` entry today; a `ck test` binary later) |

## Status legend

Same as [../slices.md](../slices.md): ✅ landed · ⏳ in progress · ⬜ not started, design locked · 🚫 blocked on an open design item.

## The slice cascade

Slices are local to this stage (`T1…T9`). Global slice numbers (the [`slices.md`](../slices.md) index) attach **at landing**; like the runtime's, they cannot be assigned before the front-end and the slices each one co-lands with do.

Each T-slice names the slice it **co-lands with** — the runner cannot inspect what the engine cannot yet do. A T-slice and its partner land in one PR: the engine slice produces the artifact, the runner slice asserts on it, and a fixture exercising both is the shared gate.

| # | Slice | What the runner gains | Co-lands with | Gating fixture | Status |
|---|---|---|---|---|---|
| [**T1**](T1-tests-eval-and-trap-core.md) | `# tests` eval + trap core | evaluate a `# tests` block through the executor; auto-DI of front-end artifacts + `MetaStream`; the `Testing::trap` reconciliation engine; soft-assert harvesting; `TestStarted/Passed/Failed` | [R1](../runtime/R1-executor-core.md) | a `# tests` block: `Assert::check` passes clean; `trap<AssertViolation>` reconciles a failing `Assert::guard`; an untrapped guard fails the suite | ⬜ |
| [**T2**](T2-diagnostic-traps-and-migration.md) | Diagnostic traps + migration | the fourth trap category — `trap<Diagnostic>`; auto-DI of `Tokens`/`Cst`/`Ast`/`Diagnostics`/`Resolved`; `# expected:` snapshots may migrate to structural traps (format never breaks) | front-end (N-slices) | the `resolve/duplicate_decl` fixture expressed as `trap<Diagnostic>(Diagnostic { code: "E0304", .. })` | ⬜ |
| [**T3**](T3-unhappy-and-raise-traps.md) | Unhappy + raise traps | `trap<UserError>` (returned errors) and `trap<_>` / `trap<SpecificError>` (raised errors); `DeferExecuted` on the error path | [R4](../runtime/R4-unhappy-path.md), [R5](../runtime/R5-raise-path.md) | a returned-error test traps `UserError`; a deliberate `Panic::raise` traps via `trap<_>`; `defer` runs on the error path | ⬜ |
| [**T4**](T4-mocked-effect-inspection.md) | Mocked-effect inspection | `test { }` mocks auto-DI'd by param type; direct state inspection (`l.entries`); `seed fn` setup; `EffectCalled/Returned` observable; the `Meta` mock | [R6](../runtime/R6-mocked-effects.md) | the [greeter](../../../tests/corpus_test_run/greeter/Main.ck) `test fn greet_uses_the_name(l: Log)` runs and passes | ⬜ |
| [**T5**](T5-runtime-and-memory-inspection.md) | **Runtime & memory inspection** | assert on actor lifecycle (`ActorSpawned/Despawned`), **memory reclaimed on stop** (`ArenaReclaimed`), leak detection (`ArenaHighWater`), buffer discipline (`BufferFrozen`), message flow; the runner observes its own per-test teardown | [R8](../runtime/R8-the-floor.md) + [M1](../memory-model/M1-arena-substrate.md) | a child actor stops and the stream shows its arena `ArenaReclaimed`; a leak test catches a climbing `ArenaHighWater` | 🚫 |
| [**T6**](T6-mutation-validator.md) | Mutation validator | perturb the DI'd AST, rerun the suite, require ≥1 trap to break per surviving mutant | front-end (AST stable) | a deliberately weak test survives a mutant; the validator flags the hole | ⬜ |
| [**T7**](T7-fuzz-validator.md) | Fuzz validator | grammar-driven inputs; acceptance = every rejection carries a stable diagnostic and the compiler never panics | type-checker | a fuzz run yields zero compiler panics and a coded diagnostic per rejection | 🚫 |
| [**T8**](T8-determinism-replay.md) | Determinism / replay | a recorded concurrent test replays to a **byte-identical meta stream** — the strongest check the harness offers | [R12](../runtime/R12-deterministic-replay.md) + [M7](../memory-model/M7-determinism-observability.md) | a recorded test's replay diffs to zero against its original stream | 🚫 |
| [**T9**](T9-bounded-arena-stress-reconcile.md) | **Bounded-arena stress & reconcile** | the *ultimate integration test*: build an actor around its bounds, drive a **saturating** workload, and gate that the static arena reservation is a **true and tight upper bound** — soundness (no OOM within bounds), tightness (no wasted headroom under saturation), enforcement (over-bound → designed `Panic::raise`, never memory unsafety); promotes `--mem` from print to reconcile gate | **R2** (typed bounded allocation) + [T5](T5-runtime-and-memory-inspection.md) | a per-factor bounded corpus actor (state / `rec<N>` / mailbox) driven at-max: `measured ArenaHighWater ≤ calculated` and approaches it per region; and over-max: the designed panic fires, no OOM | 🚫 |

The **static-metric validator** (contract validator 4) is cross-cutting rather than a T-slice: it reads the compiler's *own Rust source*, not fixtures, and already has a foothold in [`ck_driver`'s architecture test](../../../src/rust/crates/ck_driver/tests/architecture/main.rs). [validators.md](validators.md) covers all four together.

## Reaching the corpus

"Run the tests in `tests/` so we can truly see what is happening" has two targets, reached at different slices:

- **`.cktest` fixtures** — the conformance corpus. Snapshot mode runs today; `# tests` evaluation begins at **T1**, and the existing lex/parse/resolve snapshots may migrate to traps at **T2**.
- **[Corpus apps](../../../tests/corpus/README.md)** (`greeter`, `todo`, `route`) — real example programs, each a folder of real files with `test fn`s and `test {}` blocks. They become runnable through the same harness as the runner widens:
  - **greeter** at **T4** — its `test fn greet_uses_the_name(l: Log)` needs the mocked `Log` effect.
  - **todo** at **T4+** — it *authors* a domain effect (`TaskStore`) and wires providers; same mocked-effect machinery.
  - **route** when the floor (R8) lands — it spans multiple actors, so its tests assert on message flow and lifecycle off the stream (**T5**).
  - **purpose-built bounded subjects** at **T9** (post-R2) — new per-factor apps (bounded state / `rec<N>` recursion / bounded mailbox) whose whole reason to exist is to be *saturated*: driven at-max to gate that the compiler's arena reservation is a true, tight upper bound, and over-max to gate the designed OOM/`StackOverflow` panic. Unlike the happy-path apps above, these are adversarial by construction.

A corpus app is not a `.cktest` file; it is a project the runner loads through the same [page-VFS](harness.md) the module loader will use for a real build. The runner's job is identical either way: load the unit set, drive the pipeline, evaluate the `test fn`s, reconcile, report.

## How this integrates with `slices.md`

This directory is the detail doc for the **test-runner** facet of the [runtime/](../runtime/README.md) and [memory-model/](../memory-model/README.md) stages — the harness side of the [compiler-level-testing.md](../../compiler-level-testing.md) contract. When a T-slice lands: assign it its global number in [../slices.md](../slices.md) (it co-lands with its partner R/M slice, so it takes the next number after it), move its row to **Done**, and point the row at the most specific anchor here. The `T1…T8` labels are this doc's internal sequence; they are not global slice numbers.
