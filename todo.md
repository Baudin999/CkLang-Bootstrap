# The compiler's remaining ugly parts

The compiler works. This plan removes the parts that are still ugly: layout reported from a second lowering, inlining
and folding that are not MIR passes, a type checker of 2330 lines, concepts with two owners, and a few doc lies. It is a
path, not the end state. The next task is the one that makes the compiler most beautiful now, not the next line here.

## How this file works

Each phase is sized to one commit with the gate green. When a phase lands, delete its section and add one line under
`## Done`: the number and name in bold, one sentence of what landed, the short hash. Never renumber: a gap is correct.
What a phase teaches about a later phase goes into that later phase. A phase under "Waiting on the user" is a question,
not a plan: do not start it until the user has decided.

## Done

Nothing yet.

## 1. LIR owns the memory layout

Graph node `lir-owns-memory-layout`. `layout/` owns what a type is in memory: size, alignment, offsets and strides. A
function's frame is known only after LIR has selected instructions and allocated registers, and `ckc memory` reports
exactly that, from the same pipeline that emits the binary, after every MIR pass and proof has run.

Today `tolir/LirBuilder.cs` already allocates registers, then asks `layout/` for the frame
(`lowering.Frame(registers)`, `Layouts.Frame`). But `driver/LayoutReport.cs` calls `LirBuilder.Lowered` itself and zips
`mir.Functions` with `laid` to rebuild the frame lines, so `ckc memory` runs a lowering of its own beside the one the
binary uses. And `layout/` sits between `checker` and `mir` in the chain, so it cannot read `ir` slots.

The decision: `layout/` stays the one owner of offsets and keeps the frame. It computes the frame over `ir` slots, after
`tolir` has selected instructions and allocated registers, and `layout` names `foundation, ir`.

This phase is large because the layer order, the owner rules and the code have to move together. A state between fails
`scripts/test.sh`. Split it only where the gate stays green.

- [ ] Move `layout/` after `ir` in `LAYERS` and in the header table of `scripts/check-layers.sh`: `layout` names
  `foundation, ir`, and the order line puts `layout` after `ir`.
- [ ] Make `layout/LayoutRules.cs` and `layout/Layouts.cs` compute a frame over `ir` slots, and drop `FrameSlot` from
  `layout/` if `ir` slots carry what it says.
- [ ] Make `ckc memory` read the frames of the LIR the binary is emitted from. `driver/LayoutReport.cs` stops calling
  `LirBuilder.Lowered` and zipping `mir.Functions` with `laid`. It takes the LIR from the one pipeline of
  `driver/Compilation.cs`, after the MIR passes and `proofs` have run.
- [ ] Update `scripts/check-owners.sh` if a layout type moves.
- [ ] `scripts/test.sh` green before committing.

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

## 5. One owner of the language items

The names are constants on `hir/types/IntegerType.cs`, `BoolType.cs`, `CharType.cs` and `UnitType.cs`, and a string
`"Int"` is still written in `checker/RecordLiterals.cs:197`. `checker/StdlibTypes.cs:101` and `checker/Checking.cs:94`
each pick the items apart.

- [ ] Add one owner that finds `Int`, `Bool`, `Char` and `Unit` in the stdlib and hands them out, and use it in the
  three places.
- [ ] `scripts/test.sh` green before committing.

## 6. One owner of the tail-call rule

`checker/CallGraph.cs:727` (`Replace`) marks the self-calls in tail position, and `tomir/RecursionTranslation.cs` with
`mir/MirRecursion.cs` reads the mark.

- [ ] One owner decides what a tail position is, and the other places ask it.
- [ ] `scripts/test.sh` green before committing.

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

## 13. Small doc lies

- [ ] `src/CkLang.CLI/Verbs.cs:210`, the doc of `Symbols`, says it prints the refusals "the stdlib's included". The
  next sentence says that over a refused stdlib it prints nothing. Say that the refusals it prints are the program's.
- [ ] `src/CkLang.Compiler/ir/IrMachine.cs:16`, the doc on `Source`, does not say that a raise stub's lines have no
  source place. Say it.
- [ ] `CLAUDE.md` still says master holds the old Rust compiler and cuts pins (line 4), and that a validator lands work
  on `more-ir` (line 54). Say what master holds now and that work lands on master.
- [ ] `scripts/test.sh` green before committing.

## 14. The proofs know a remainder of known operands

`tests/cktest/operator_division_runs.cktest` pins three warnings under `# warnings`: `E0795: 11, 22`, `E0795: 11, 44`
and `E0795: 13, 4`. The program divides and takes the remainder of known operands, so the language rules give each a
known result and the warnings are false. The proofs lose them in `proofs/Interval.cs` lines 140 to 147:
`SignedRemainder` and `UnsignedRemainder` (and the unsigned divide beside them) answer `Of(at)`, the whole range of the
type.

- [ ] Give `SignedRemainder` and `UnsignedRemainder` an interval of known operands in `proofs/Interval.cs`, the signed
  one with the sign of the dividend. Derive the expected results from the rules, not from a run.
- [ ] Remove each warning that no longer holds from `tests/cktest/operator_division_runs.cktest`. All three likely go.
  A warning that stays needs its reason written next to it.
- [ ] `scripts/test.sh` green before committing.

## 15. The strings corpus entry

After the foundation above. A program in `tests/corpus/strings` that takes a string, splits it on space and prints each
word, reverses a string, and more, so the string implementation is robust. It follows `tests/corpus/README.md`: a
`Strings.ck` and `Strings.ckh`, a `Main.ck` with `// returns:` and one `// prints:` line per line written, derived from
the language rules and not from a run. Today only `tests/corpus/greeting/Main.ck` uses a `String` at all.

- [ ] Write the program and let each gap it shows in the string implementation become its own phase here.
- [ ] `scripts/test.sh` green before committing.

## Waiting on the user

Open questions. None is a plan yet.

### 16. `++` through Concat

`checker/TypeChecker.cs:326` (`VisitAppend`) reads `++` as an append in place, the one place the stdlib's `Concat` is
read. Routing it through the trait is not settled: `tests/stdlib/Operators.ck` lines 89 to 91 give `++` a summed bound
(`String<2> ++ String<3> -> String<5>`), `tests/stdlib/Prelude.ck`
lines 590 to 600 say the `Concat` impl waits on OQ#25, and an append in place keeps the capacity of its list. The
question: does `++` stay an append in place, or become a `Concat` call with a summed bound, and what does that cost
the in-place append?

### 17. Monomorphization as a MIR pass

Graph node `ckc-mir-passes` wants monomorphization as a MIR pass. Today the checker's call graph
(`checker/CallGraph.cs`, `hir/checked/FunctionInstance.cs`) decides the instances and `tomir/MirBuilder.cs`,
`FunctionNames.cs` and `FunctionState.cs` build each one while translating the HIR, so no MIR holds a type parameter.
As a pass it would need MIR to carry type parameters, which is a redesign of the MIR and of how calls name instances.
The question: is that redesign wanted, or does monomorphization stay with the call graph and the MIR builder?

### 18. A stdlib path in a refusal

How a stdlib unit's path renders in a refusal is open: the full path or `stdlib/Crash.ck`. The recommendation is the
short form. Two tests pin the full path `/tests/stdlib/Crash.ck`:
`tests/cktest/stdlib_duplicate_function_reads_no_program.cktest` (line 25) and
`tests/cktest/stdlib_function_parameter_declared_twice_refuses.cktest` (line 27). Once decided: change the rendering
where a refusal prints a unit's path, update both tests, and run `scripts/test.sh`.

## Branches waiting

Not phases. Committed and not landed.

- `worktree-agent-a2f555216351bcaaa` at `80df4a45`, proofs across calls. It needs a full review: its test derivations
  were written from flow output.
- `worktree-agent-ac3dd9b78ac1d3419` at `7c9c054c`, call statements and `clear` as a value, with the in-place MIR pass.
  An index in a region write matches only when both sides spell the same integer literal, which is a shortcut. The
  occupancy check is not proven away. `Type::fn()` on a type is open.
- `worktree-agent-acb38d867d28aa5cd` at `4ac07fa3`, requirements made in one place. Its new test pins a false warning
  until phase 14 lands, and it rebases after the proofs-across-calls branch.
- `machine-guard` and `nested-patterns`: one commit each, not on master. The user judges them.
