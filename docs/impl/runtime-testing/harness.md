# The harness — loader, driver, comparator, CLI

This is the mechanics of the runner's outer loop: how a fixture or a [corpus](../../../tests/corpus/README.md) app becomes a set of pages, how the pages are driven through the compiler, and how results are compared or evaluated. The contract these mechanics serve is [compiler-level-testing.md](../../compiler-level-testing.md); the artifacts they produce are consumed by [auto-di.md](auto-di.md) and [trap-and-observe.md](trap-and-observe.md).

## What ships today

The snapshot half of the harness is landed and is the floor every later slice builds on:

- **Fixture parser + page-VFS** — [`ck_cktest::parse`](../../../src/rust/crates/ck_cktest/src/lib.rs) splits a `.cktest` file on `# page:`, `# expected:`, and `# tests` directives into a `CkTest { pages, expected, tests_block }`. The `# tests` block is preserved **verbatim** and not yet evaluated.
- **Pipeline driver (snapshot form)** — `ck_cktest::render` runs lex → parse → name-resolution (collect) over every page and renders `tokens` / `cst` / `diagnostics` strings. One [`Interner`](../../../src/rust/crates/ck_hir) spans the whole fixture, mirroring how a real build resolves a module set.
- **Comparator + bless** — [`ck_driver`'s conformance test](../../../src/rust/crates/ck_driver/tests/conformance.rs) walks `tests/`, compares each rendered section to the fixture's `# expected:` body byte-for-byte, and under `CK_BLESS=1` rewrites the fixture instead. `render_blessed` round-trips: parse → bless → parse → bless is a fixed point.

The format and the bless workflow are documented for fixture authors in [tests/README.md](../../../tests/README.md). This doc covers how that driver grows into an evaluator.

## Two result surfaces, one fixture

A `.cktest` file carries two independent ways to state an expectation, and the runner serves both at once:

| Surface | Shape | How the runner checks it | Lands |
|---|---|---|---|
| `# expected: <kind>` | a byte-stable golden snapshot of a stage's output | render the stage, compare bytes (or bless) | shipped |
| `# tests` | CkLang `test fn`s using `Testing::trap` + `Assert::*` | evaluate each `test fn` through the executor; reconcile | T1 onward |

These are **additive**. A fixture may have only snapshots (every fixture in `tests/lex`, `tests/parser`, `tests/resolve` today), only a `# tests` block, or both during migration. The on-disk format never breaks: [compiler-level-testing.md](../../compiler-level-testing.md) commits that `# expected:` is a v0 affordance and `# tests` is its structural successor, and a fixture migrates one expectation at a time. The migration lever is [T2](T2-diagnostic-traps-and-migration.md) (diagnostic traps); see [validators.md](validators.md) for why a migrated fixture is *stronger* than the snapshot it replaces.

## The evaluation loop

Evaluating a `# tests` block is the runner's central new mechanism. For one fixture:

1. **Load** — parse pages into the VFS (shipped). The pages are the *unit under test*; the `# tests` block is the *test module*.
2. **Compile the unit** — drive the pages through the front-end: lex → parse → name-resolution → type-check → effect graph. The artifacts produced at each stage are retained, not discarded, so the binder can inject them ([auto-di.md](auto-di.md)). Diagnostics accumulate across stages.
3. **Parse the test module** — the `# tests` body is parsed as CkLang source in a synthetic module whose imports include the test framework's types and effects ([compiler-level-testing.md](../../compiler-level-testing.md#tests-separator)). Its `test fn`s are resolved and type-checked against the unit's symbols plus the injectable surface.
4. **For each `test fn`**:
   a. compute its **DI surface** from the parameter list ([auto-di.md](auto-di.md));
   b. **bind** each parameter — a compiler artifact from step 2, or a fresh effect mock;
   c. **evaluate** the body through the [executor](../runtime/README.md), which emits a [`MetaStream`](../../meta-substrate.md) and routes failures to the trap engine ([trap-and-observe.md](trap-and-observe.md));
   d. **reconcile** declared traps against fired failures, **harvest** failed soft asserts off the stream, and emit `TestStarted` / `TestPassed` / `TestFailed`.
5. **Report** — collect per-test outcomes into a [failure report](failure-report.md).

Steps 4c–4d are gated on the executor: a `# tests` block cannot run before [R1](../runtime/R1-executor-core.md). Step 2's later stages (type-check, effect graph) gate which artifacts the binder can offer — the runner offers exactly what the front-end can already produce, no more.

## Hermeticity and parallelism

Each fixture is self-contained: its pages are a private VFS, and [each `test fn` gets fresh mock state](../../effects.md#mocks-as-parameters). Two fixtures share nothing on disk and nothing in memory beyond the immutable compiler. This is what [compiler-level-testing.md](../../compiler-level-testing.md#why-a-virtual-file-system-not-real-files-on-disk) buys: fixtures are **embarrassingly parallel** — the runner may evaluate them on a thread pool with no cross-fixture coordination.

Within a fixture, `test fn`s are isolated by the same construction (fresh mocks, fresh executor state per invocation). Whether the runner parallelizes *within* a fixture is a scheduling choice, not a correctness one; the [determinism](runtime-inspection.md#determinism-as-a-testable-property) of any single `test fn` is unaffected because each runs against its own executor and stream.

## Corpus apps are loaded through the same VFS

A [corpus](../../../tests/corpus/README.md) app — `greeter`, `todo`, `route` — is **not** a `.cktest` file. It is a folder of real `.ck` / `.ckh` source plus `config.{env}.ck`. The runner loads it through the *same page-VFS the module loader uses for a real build*: read the files, form the unit set, resolve the module closure. From step 2 onward the evaluation loop is identical to a fixture's — the unit is the app, and the `test fn`s are the ones declared in the app's source (e.g. [greeter's `greet_uses_the_name`](../../../tests/corpus_test_run/greeter/Main.ck)).

The difference is only at the edges:

- **Provider resolution.** A fixture's `# tests` block runs against bundled mocks. A corpus app additionally has a `config.{env}.ck` selecting *production* providers — but **tests still resolve effects to their bundled `test {}` mocks**, implicitly, ignoring the config ([effects.md](../../effects.md#writing-tests); greeter's [config.dev.ck](../../../tests/corpus_test_run/greeter/config.dev.ck) is the production path only). So the runner ignores `config.*.ck` when running `test fn`s and consults it only for a real `ckc run`.
- **Entry point.** A real run starts at `actor Main`; a test run does not — it invokes `test fn`s directly. Running the app (vs. testing it) is the executor's job, reached at [R8](../runtime/R8-the-floor.md).

Reaching each corpus app is tracked in [README · reaching the corpus](README.md#reaching-the-corpus).

## CLI and discovery

Today discovery is a single `#[test] fn cktest_fixtures_match_goldens` that recursively globs `*.cktest` under `tests/`, so `cargo test --test conformance` *is* the runner and `CK_BLESS=1` is its one flag. That is sufficient while the only surface is snapshots.

As the `# tests` evaluator lands, the runner grows a real entry point — `ck test` in [`ck_driver`](../../../src/rust/crates/ck_driver/src/lib.rs) (an empty stub today). Its shape:

- **Discovery** — the same recursive `*.cktest` walk, plus corpus-app discovery (a folder containing a `Main.ck` and at least one `test fn`).
- **Selection** — run a subset by path, by fixture, or by test name; the snapshot and `# tests` surfaces are selectable independently.
- **Reporting** — for humans, a rendered summary; for the AI loop, the structured [failure report](failure-report.md) emitted as meta events. Both consume the same report value; rendering is downstream.
- **Bless** — unchanged: `CK_BLESS=1` rewrites snapshots. Traps are not blessable — they are authored, not generated — which is precisely why a migrated fixture is a stronger artifact.

The CLI is deliberately the *last* concern: [compiler-level-testing.md](../../compiler-level-testing.md#whats-not-in-this-document) defers "test discovery, parallelism, and reporting CLI" as implementation details independent of the contract. They land incrementally and do not gate any T-slice.
