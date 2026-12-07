# The compiler's remaining ugly parts

The compiler works. This plan removes the parts that are still ugly: layout reported from a second lowering, inlining
and folding that are not MIR passes, a type checker of 2330 lines, concepts with two owners, and a few doc lies. It is a
path, not the end state. The next task is the one that makes the compiler most beautiful now, not the next line here.

## How this file works

Each phase is sized to one commit with the gate green. When a phase lands, delete its section and add one line under
`## Done`: the number and name in bold, one sentence of what landed, the short hash. Never renumber: a gap is correct.
What a phase teaches about a later phase goes into that later phase. A question the user has not decided goes under
"Waiting on the user", and is no plan until he has.

## Done

- **1. LIR owns the memory layout**: `layout/` sits after `ir` and lays out each function's `IrFrame` over its slots
  once registers are allocated, and `ckc memory` reports the LIR of the one lowering the binary is emitted from.
  3c06ba58
- **14. The proofs know a remainder of known operands**: a remainder takes its dividend's sign nearer 0 than its
  divisor and an unsigned quotient lies among its operands' quotients, so `operator_division_runs` loses its three
  false warnings. 636effae
- **11. Delete the unused parameter of `Invariants.Hold`**: `Hold` and its rules take the project alone; no rule read
  the stdlib.
- **13. Small doc lies**: the doc of `Symbols` says its refusals are the program's, the doc of
  `IrMachine.Source` says a raise stub has no source place, and `CLAUDE.md` says master holds the C# compiler and work
  lands on master.
- **7. One owner of finding the entry point**: `checker/EntryPoint.cs` finds `main` and checks its result
  type, and `Project`, `CheckedProject` and `Checking` ask it.
- **8. Stdlib units are loaded from the folder**: `Stdlib.Load` reads every file of the folder and finds Operators and
  Types by the module each declares, with Operators parsed first.
- **18. A stdlib path in a refusal**: a stdlib unit goes by `stdlib/Crash.ck` in a refusal, whatever directory it was
  read from; a program's files keep their names.
- **5. One owner of the language items**: `LanguageItems` finds the stdlib's `Int`, `Bool`, `Char` and `Unit` once and the
  checked program hands them out, `LanguageNames` holds the only spelling of their names, and the resolver requires all four.
  false warnings.
- **10. `StoredOf` is not a ternary chain**: `CheckedProgram.StoredOf` is guards that return, one `if` per local kind,
  and the throw last.
- **9. `Passing.Word` moves into `tomir`**: `tomir/ParameterPassing.cs` owns how a parameter of a type passes, whether it
  takes a word of its call and whether its value passes as a scalar word or an address; the cases of `Passing` stay in
  `hir/checked/`.
- **6. One owner of the tail-call rule**: `hir/TailPositions.cs` says what a tail position is, the checker marks the
  self-calls there in place, and `tomir` asks the same rule instead of walking `if` and `match` a second time.

## 2. Inlining is a MIR pass of its own

Graph node `ckc-mir-passes`: every optimisation is a MIR pass, and inlining is one. No file in `mir/` or `tomir/`
inlines today. `MirCall` (`mir/MirCall.cs`) has one target, `Callee`, so the pass reads one call shape.

- [ ] Add `mir/Inlining.cs` as a MIR pass of its own, run by the driver beside closure conversion
  (`mir/ClosureConversion.cs`) and `proofs/`. A cktest shows the inlined body in `ckc mir`.
- [ ] `scripts/test.sh` green before committing.

## 3. Folding is a MIR pass of its own

Graph node `ckc-mir-passes`: folding is a separate MIR pass, none in HIR lowering. `checker/KnownValues.cs` decides what
is known before the program runs and holds the one dead-branch rule. Its readers are in the checker: `CallGraph.cs`,
`CheckedProgram.cs`, `CheckerState.cs`, `Checking.cs`, `Constants.cs`, `DecimalLiterals.cs`, `FloorLeaves.cs`,
`ForLoops.cs`, `MatchPatterns.cs`, `Scopes.cs`, `TypeChecker.cs` and `Writes.cs`. In `tomir/`, `FunctionState.cs` reads
it for `Built`, `Arms`, `Choose` (line 115), `Decides` and `Matched`, and the translation drops the dead branch while it
builds the MIR.

There is a constraint, written in `checker/CallGraph.cs` lines 82 to 85: a call in dead code is no site, and a call
inside a test of a type parameter is a site only in the specialisations where the test holds. A dead branch under a test
of a type parameter may hold calls that have no instance, so MIR cannot translate both branches there. So the
translation keeps asking `KnownValues` for the branch of a test of a type parameter. What moves is the rest: folding of
known integers and booleans, and a branch whose condition is a constant in the MIR, including one that only becomes
constant after inlining.

- [ ] Add `mir/Folding.cs` as a MIR pass of its own that folds constants and removes a branch whose condition is a
  constant. Keep `KnownValues` as the one owner of the rule for a test of a type parameter, and say so in the pass's
  doc.
- [ ] Delete from `tomir/` what the pass makes redundant, and show that with a cktest.
- [ ] `scripts/test.sh` green before committing.

## 4. Split `TypeChecker` along its jobs

`checker/TypeChecker.cs` is 2330 lines and implements both `IHirExpressionVisitor<CkType>` and
`IHirStatementVisitor<bool>`. It holds the statements, the calls, the appends (`VisitAppend`), the lambdas and the
narrowing of unions in one class. Siblings such as `checker/MatchPatterns.cs` and `checker/Writes.cs` show the shape:
a job of its own, reached from the checker.

- [ ] Read the class by job and list the jobs in the commit message. Move one job at a time into a class of its own in
  `checker/`, keeping `TypeChecker` as the visitor that dispatches. This is one commit only if the gate stays green at
  the end. If the moves cannot all land together, the first commit moves the statements and the rest become phases
  here.
- [ ] `scripts/test.sh` green before committing.

## 6. One owner of the tail-call rule

`checker/CallGraph.cs:727` (`Replace`) marks the self-calls in tail position, and `tomir/RecursionTranslation.cs` with
`mir/MirRecursion.cs` reads the mark.

- [ ] One owner decides what a tail position is, and the other places ask it.
- [ ] `scripts/test.sh` green before committing.

## 9. `Passing.Word` moves into `tomir`

`hir/checked/Passing.cs` holds the cases `Lambda`, `Function` and `On`, and the rule `Word`. The cases stay in
`hir/checked/`: the checker writes them (`checker/TypeChecker.cs` lines 1216, 1545 and 1552) and
`checker/CallGraph.cs` reads them. Only `Passing.Word`, which says whether a parameter takes a word of its call,
moves to `tomir/`, where its callers are: `tomir/CallTranslation.cs` lines 94 and 95,
`tomir/FunctionTranslation.cs:121` and `tomir/RecursionTranslation.cs:184`.

- [ ] Move `Word` to `tomir/`. Done when no `Passing.Word` is left in `hir/`.
- [ ] `scripts/test.sh` green before committing.

## 10. `StoredOf` is not a ternary chain

`checker/CheckedProgram.cs:49`: `StoredOf` is a chain of ternaries, five `is` tests and a throw,
against NAVARONE rule 5. (No failure stands behind giving it an interface, so this phase does not add one.)

- [ ] Write it as guards that return, one `if` per local kind, and the throw last.
## 7. One owner of finding the entry point

`driver/Project.cs:125` checks that `main` exists, `driver/CheckedProject.cs:50` finds it again, and
`checker/Checking.cs:369` checks its result type.

- [ ] One owner finds the entry point and checks it, and the three places ask it.
- [ ] `scripts/test.sh` green before committing.

## 8. Stdlib units are loaded from the folder

`driver/Stdlib.cs` names eight files in constants, fixes their order in `Units`, and reads `OperatorsUnit = 3` and
`TypesUnit = units[1]` by position.

- [ ] Read the stdlib folder, find each unit by what it declares, and keep the one parse order that `Operators.ck`
  needs.
- [ ] `scripts/test.sh` green before committing.

## 11. Delete the unused parameter of `Invariants.Hold`

`driver/Invariants.cs:33`: `Hold(Project project, Stdlib stdlib)`. Every rule in `Rules` is `(project, _)`, so `stdlib`
is read by nothing. The `Rules` tuple type carries a `Stdlib` too.

- [ ] Remove the parameter from `Hold`, from the `Rules` delegate, and from the callers in `src/CkLang.CLI/Verbs.cs:193`
  and `src/CkLang.CLI/TestRun.cs:136`. Check whether `Over()!` in `TestRun.cs:136` becomes dead and delete it if so.
  `loaded` in `Verbs.cs:193` stays.
- [ ] `scripts/test.sh` green before committing.

## 12. Dense code against NAVARONE.md

No tool finds it. Read the compiler file by file against `~/.claude/rules/NAVARONE.md`, which lives outside the repo:
a nested ternary, a condition that does two things, a step hidden in an argument, a signature that lies about null. Fix
per file. One file, one commit, until none is left. `navarone` shows the signals of each file you touch.

- [ ] Start with the largest: `checker/TypeChecker.cs` after phase 4, then `checker/CallGraph.cs`,
  `checker/MatchPatterns.cs`, `checker/TypeResolver.cs`, `checker/KnownValues.cs`.
- [ ] `scripts/test.sh` green before each commit.

## 15. The strings corpus entry

After the foundation above. A program in `tests/corpus/strings` that takes a string, splits it on space and prints each
word, reverses a string, and more, so the string implementation is robust. It follows `tests/corpus/README.md`: a
`Strings.ck` and `Strings.ckh`, a `Main.ck` with `// returns:` and one `// prints:` line per line written, derived from
the language rules and not from a run. Today only `tests/corpus/greeting/Main.ck` uses a `String` at all.

- [ ] Write the program and let each gap it shows in the string implementation become its own phase here.
- [ ] `scripts/test.sh` green before committing.

## 16. `++` is Concat, and `append` fills free slots

Graph node `list-concat-and-append`. `checker/TypeChecker.cs:329` (`VisitAppend`) reads `++` as an append in place. The
decision: `a ++ b` is Concat. From `List<X, N>` and `List<X, M>` it makes a new `List<X, N + M>` by the size arithmetic
and changes neither list, so it can never overflow, as `String<2> ++ String<3>` is `String<5>` in
`tests/stdlib/Operators.ck` lines 89 to 91. `append` puts the items of B into the free slots of A: A keeps its type
`List<X, N>`, the write is in place (`mut xs with xs.append(ys)`), and an append not proven to fit is a compile error.
`tests/stdlib/Prelude.ck` lines 590 to 600 say the `Concat` impl waits on OQ#25.

- [ ] Route `++` through the stdlib's `Concat` and give it the summed bound. Move the in-place fill to `append`.
- [ ] Cktests that show `List<X, 2> ++ List<X, 3>` is a `List<X, 5>` with both operands unchanged, and that `append`
  keeps its list's type and refuses what is not proven to fit.
- [ ] `scripts/test.sh` green before committing.

## Branches waiting

Not phases. Committed and not landed.

- `worktree-agent-a2f555216351bcaaa` at `80df4a45`, proofs across calls. It needs a full review: its test derivations
  were written from flow output.
- `worktree-agent-ac3dd9b78ac1d3419` at `7c9c054c`, call statements and `clear` as a value, with the in-place MIR pass.
  An index in a region write matches only when both sides spell the same integer literal, which is a shortcut. The
  occupancy check is not proven away. `Type::fn()` on a type is open.
- `machine-guard` and `nested-patterns`: one commit each, not on master. The user judges them.
