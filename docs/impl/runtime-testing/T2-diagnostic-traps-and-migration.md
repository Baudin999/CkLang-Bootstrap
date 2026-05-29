# T2 — Diagnostic traps + snapshot migration

| | |
|---|---|
| **Phase** | The evaluator |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [T1](T1-tests-eval-and-trap-core.md) (the evaluator + trap engine) |
| **Co-lands with** | the front-end ([resolution N-slices](../resolution/README.md); any stage that emits diagnostics) |
| **Front-end prerequisite** | the artifacts a diagnostic test inspects: `Tokens` / `Cst` / `Ast` / `Diagnostics` / `Resolved` |
| **Global slice #** | assigned at landing |

The slice that adds the **fourth trap category** — compile diagnostics — and with it the lever that migrates the existing snapshot fixtures to structural traps.

> **Interim shipped (pre-T1).** A text-only `# trap` block now lives in the
> `.cktest` format (`ck_cktest::diag_trap`): hand-authored `E####: line, col`
> lines reconciled strict-exhaustively against the actual diagnostics, coexisting
> with the `# expected: diagnostics` snapshot. It needs no evaluator, so it gives
> authored-intent diagnostic assertions today (the `tests/parser/record/` error
> fixtures use it). When this slice lands, `# trap` lines migrate mechanically to
> `Testing::trap<Diagnostic>` calls inside `# tests`, and the snapshot retires.

## Goal

- The [diagnostic trap category](trap-and-observe.md#the-split-raise-transport-vs-stream-observed): a fixture that should fail to compile declares `trap<Diagnostic>(Diagnostic { code: "E0304", .. })`, and the front-end's accumulated `Diagnostics` are replayed through the [trap engine's hook](trap-and-observe.md#the-executor--engine-hook) as the fourth category — same matching algorithm, no special case.
- [Auto-DI](auto-di.md) of the front-end artifacts (`Tokens`, `Cst`, `Ast`, `Diagnostics`, `Resolved`), so a test can both trap a diagnostic *and* inspect the artifact: `test fn dup(diags: Diagnostics) { Testing::trap<Diagnostic>(…); Assert::contains(diags.codes, "E0304", …) }`.
- The [migration mechanics](harness.md#two-result-surfaces-one-fixture): a fixture may carry both `# expected:` snapshots and a `# tests` block, and an expectation moves from one to the other without breaking the on-disk format.

## Gating fixture

The existing [`tests/resolve/duplicate_decl.cktest`](../../../tests/resolve) expressed as a structural trap — `trap<Diagnostic>(Diagnostic { code: "E0304", .. })` over its pages — reconciling against the resolver's real duplicate-declaration diagnostic. Once it passes as a trap, its `# expected: diagnostics` snapshot is redundant and may be retired.

## Scope

- **In:** the `Diagnostic` trap category; front-end artifact auto-DI; the snapshot↔trap coexistence and one-at-a-time migration; the [stronger-than-snapshot](validators.md#mutation-reuses-the-injected-ast) property that makes a migrated fixture mutation-testable.
- **Out:** runtime failure categories ([T3](T3-unhappy-and-raise-traps.md)); the mutation validator that exploits the migrated traps ([T6](T6-mutation-validator.md)).

## Blocked on

Nothing beyond T1 and the front-end stages whose diagnostics it traps. This slice needs no runtime beyond R1 — a diagnostic test compiles the pages and traps the diagnostic; it need not *run* them. That makes T2 the earliest high-value migration slice: every coded diagnostic the compiler can emit becomes reachable from an authored trap, satisfying [contract point 2](../../compiler-level-testing.md#why-this-exists-and-why-it-co-evolves-with-the-compiler) (every diagnostic reachable from a fixture).

## Open questions / to refine

- Whether to bless-assist migration — a tool that proposes a `trap<Diagnostic>` from an existing `# expected: diagnostics` snapshot for the author to confirm. The trap itself is never auto-blessed (intent is authored), but suggesting the starting point is ergonomic.
- The order in which the shipped `lex` / `parse` / `resolve` snapshot corpus migrates; not all snapshots have a diagnostic to trap (a clean-parse fixture asserts structure, not failure), so some stay snapshot-shaped until `Ast`-structural assertions are ergonomic.
