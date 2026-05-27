# T6 — Mutation validator

| | |
|---|---|
| **Phase** | Validators |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [T1](T1-tests-eval-and-trap-core.md) (the evaluator) + [T2](T2-diagnostic-traps-and-migration.md) (traps to break) |
| **Co-lands with** | the front-end once the AST is stable |
| **Front-end prerequisite** | a stable AST and the [auto-DI binder](auto-di.md) that already injects it |
| **Global slice #** | assigned at landing |

The [second contract validator](validators.md#the-four-and-where-they-land): tests are only as good as their coverage, and the mutation validator measures that coverage by breaking the code and demanding a test notice.

## Goal

Perturb the AST under test (the compiler's, or for an integration test the fixture's), rerun the suite, and **require at least one `trap` to break per surviving mutant**. A mutant no test catches is a hole in the suite, reported as such. The validator reuses the [auto-DI binder](validators.md#mutation-reuses-the-injected-ast): the same machinery that injects an `Ast` swaps in a mutated copy before the run — a transform inserted into the [evaluation loop](harness.md#the-evaluation-loop), not a new data path.

Initial mutation classes ([contract](../../compiler-level-testing.md#2-mutation-validator)): boolean-operator flip, comparison-operator flip, off-by-one in integer literals, drop-statement, swap-arms in `match`. The set grows with the language.

## Gating fixture

A fixture with a deliberately weak `test fn` — one that asserts too little — and a mutation that the weak test fails to catch: the validator reports the surviving mutant as a coverage hole. Strengthening the test (so a trap breaks under the mutant) clears the report.

## Scope

- **In:** AST mutation over the DI'd tree; the per-mutant rerun; the survivor report; the initial five mutation classes.
- **Out:** fuzzing ([T7](T7-fuzz-validator.md)); the static-metric validator ([validators.md](validators.md#the-static-metric-validator-already-has-a-foothold)).

## Blocked on

Nothing beyond a stable AST and T1/T2. Mutation is the validator that makes [T2's migration pay off](validators.md#mutation-reuses-the-injected-ast): a `# expected:` snapshot pins output text and has no intent to break, so mutation can only test fixtures whose expectations are **traps**. The more of the corpus migrated to traps, the more mutation can validate.

## Open questions / to refine

- The full mutation-class catalog beyond the initial five — grows with the compiler's expressiveness ([contract defers it](../../compiler-level-testing.md#whats-not-in-this-document)).
- Mutant-selection budget: exhaustive mutation is expensive; a sampling or prioritization strategy keeps the validator inside the [Go-speed](../../principles.md#the-hard-tradeoff) build budget.
