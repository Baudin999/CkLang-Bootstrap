# The four validators

[compiler-level-testing.md](../../compiler-level-testing.md#layered-validators) locks four validators, and states that **all four are required** for the language to evolve safely: assertions assert *intent*; the other three stress-test the tests and the architecture themselves. This doc maps the four onto the runner and the T-cascade.

> *"A compiler that has assertions but no mutation testing cannot tell whether its tests are actually exercising behavior. A compiler that has assertions and mutation but no fuzzing has not been told what its grammar does with garbage. A compiler that has all three but no structural metrics will architect itself into incoherence within a release."* — the contract. The four are a chain, each catching a class the others cannot.

## The four, and where they land

| # | Validator | What it catches | Runner mechanism | Slice |
|---|---|---|---|---|
| 1 | **Assertion** | a behavior the test asserts is wrong | run each `test fn`, reconcile traps, harvest soft asserts | [T1](T1-tests-eval-and-trap-core.md) |
| 2 | **Mutation** | a behavior **no** test asserts (a coverage hole) | perturb the DI'd AST, rerun the suite, require ≥1 trap to break per surviving mutant | [T6](T6-mutation-validator.md) |
| 3 | **Fuzz** | the compiler crashes instead of producing a diagnostic | grammar-driven inputs; require a coded diagnostic per rejection and **zero panics** | [T7](T7-fuzz-validator.md) |
| 4 | **Static-metric** | the compiler's own source rotting into incoherence | analyze the compiler's Rust source; ratcheted thresholds | cross-cutting (below) |

Validators 1–3 converge on the [meta stream](runtime-inspection.md) as the artifact they assert against and replay through. Validator 4 is independent — it reads source and module graphs, not runtime state.

## Mutation reuses the injected AST

The mutation validator reuses the [auto-DI binder](auto-di.md): the same machinery that injects an `Ast` into a test can replace the compiler's AST (or, for integration tests, the fixture's AST) with a mutated copy before the run. No new data path — mutation is a *transform* inserted into step 3 of the [evaluation loop](harness.md#the-evaluation-loop). Initial mutation classes ([contract](../../compiler-level-testing.md#2-mutation-validator)): boolean-operator flip, comparison-operator flip, off-by-one in integer literals, drop-statement, swap-arms in `match`. The set grows with the language.

This is why a fixture **migrated from a snapshot to a trap** ([T2](T2-diagnostic-traps-and-migration.md)) is strictly stronger: a `# expected:` snapshot pins *output text* and cannot tell intent from incident, so mutation has nothing to break. A `trap<Diagnostic>(Diagnostic { code: "E0304", .. })` pins *intent* — mutate the resolver's duplicate-detection and the trap stops firing, exactly the signal mutation looks for. Snapshots are blessable (generated); traps are authored — and only authored intent can be mutation-tested.

## The static-metric validator already has a foothold

Validator 4 reads the compiler's own source and rejects regressions in architectural shape — [LCOM](../../compiler-level-testing.md#4-static-metric-validator) per type, dependency-direction checks, cyclomatic ceilings ratcheted down over time, forbidden-import lists with justified allow-lists. It is the machine-readable form of the project's [quality contract](../README.md) and runs without fixtures.

It is the one validator that **already exists in part**: [`ck_driver`'s architecture test](../../../src/rust/crates/ck_driver/tests/architecture/main.rs) enforces dependency direction across the workspace crates today. Growing it — adding LCOM, complexity ceilings, and the ratchet discipline — is incremental and tied to the compiler's source maturing, not to any single T-slice. Its outputs are `Diagnostic`-shaped, presented identically to compile errors.

## Co-evolution schedule

The validators are not optional, but they have a natural order tied to compiler-stage maturity (the [contract's table](../../compiler-level-testing.md#co-evolution-which-validator-lands-when), read against the T-cascade):

| Compiler maturity | Required validators | Slice |
|---|---|---|
| Lexer / parser exist | Assertion over `Tokens` / `Cst` / `Ast` (snapshot today; trap at T2) | shipped → T2 |
| Name resolution exists | + the assertion evaluator runs `# tests` | T1, T2 |
| Type checker exists | + fuzz (grammar-driven, no panics + stream coverage) | T7 |
| AST stable | + mutation (mutate the AST, check traps fire) | T6 |
| Interpreter + meta substrate exist | + integration tests over `MetaStream` | T1, T4, T5 |
| Compiler source-stable | + static-metric over the compiler's own source | cross-cutting |

The schedule is not "build the compiler, then a test framework." It is "every compiler-stage PR includes the validator extension that exercises it." A stage that lands without its validator extension is incomplete — which is why these are T-slices co-landing with their producing stages, not a deferred quality pass.

## Three-layer enforcement

Each validator must enforce in all three layers the project's [quality contract](../README.md) requires, so no gate can be bypassed:

- **as a test** — the validator runs under `cargo test` (the conformance and architecture tests already do), failing the build on regression;
- **pre-commit** — the same check blocks the commit locally;
- **CI** — the same check blocks the merge.

A validator wired in only one layer is bypassable; all three is the minimum. This applies to the static-metric ratchets especially: when a violation is fixed, the threshold is tightened in the **same** change, or the gate is a ceiling rather than a ratchet.
