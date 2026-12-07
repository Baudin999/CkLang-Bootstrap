# The compiler's remaining ugly parts

The compiler works. This plan removes the parts that are still ugly: layout that belongs to LIR, a call that names its
target in several fields, a type checker of 2330 lines, concepts with two owners, and a few doc lies. It is a path, not
the end state. The next task is the one that makes the compiler most beautiful now, not the next line here.

## How this file works

Each phase is sized to one commit with the gate green. When a phase lands, delete its section and add one line under
`## Done`: the number and name in bold, one sentence of what landed, the short hash. Never renumber: a gap is correct.
What a phase teaches about a later phase goes into that later phase.

## Done

Nothing yet.

## 1. LIR owns the memory layout

Graph node `lir-owns-memory-layout`. Today `layout/` sits between `checker` and `mir` in the layer chain, and
`tolir/FunctionLowering.cs` asks it for every frame through `Layouts.Frame`. The frame types `FrameLayout` and
`FrameSlot` live in `layout/`, and `ir/IrFrame.cs` holds a second description of the same frame. `ckc memory` reports
through `driver/LayoutReport.cs`, which calls `LirBuilder.Lowered` and then zips `mir.Functions` with `laid` to rebuild
the frame lines, so it runs the lowering a second time beside the one the binary uses. The target is
`ir <- layout <- tolir`, with one owner of a function's frame.

The node's reason: `layout/` owns what a type is in memory, its size, alignment, offsets and strides. A function's frame
is not a type. It depends on which values live in registers and which in slots, so it is known only after LIR has
selected instructions and allocated registers. LIR is the step that turns the program into its actual memory layout,
frames included. `ckc memory` reports exactly that, from the same pipeline that emits the binary, after every MIR pass
and proof has run.

This phase is large because the layer order, the owner rules and the code have to move together. A state between fails
`scripts/test.sh`. Split it only where the gate stays green.

- [ ] Move `layout/` after `ir` in `LAYERS` and in the header table of `scripts/check-layers.sh`: `layout` names
  `foundation, ir`, `tolir` names `foundation, mir, ir, layout`, and the order line no longer puts `layout` before
  `mir`.
- [ ] Give a function's frame one owner: fold `layout/FrameLayout.cs`, `layout/FrameSlot.cs` and the frame half of
  `ir/IrFrame.cs` into one type, built once in `tolir/FunctionLowering.cs`.
- [ ] Make `ckc memory` read the frames of the LIR the binary is emitted from. `driver/LayoutReport.cs` stops zipping
  `mir.Functions` with `laid` and reads `IrFrame` from `lir.Functions`. It takes that LIR from the one pipeline of
  `driver/Compilation.cs`, after the MIR passes and `proofs` have run, never from a lowering of its own.
- [ ] `layout/` keeps the type layouts only (`TypeLayout`, `RecordLayout`, `BoundedLayout`, `DataLayout`,
  `ScalarLayout`, `FieldLayout`, `LayoutRules`, `Layouts`) and loses `Layouts.Frame`.
- [ ] Update `scripts/check-owners.sh`: the `layout/` owner rows and `LAYOUT_TYPES` follow the moved types.
- [ ] Update `CLAUDE.md`: the layer text names the new order, the line "master holds the old Rust compiler and still
  cuts pins" is replaced by what master holds now, and "lands the work on `more-ir`" becomes "lands the work on
  master".
- [ ] `scripts/test.sh` green before committing.

## 2. One CallTarget, and inlining as a MIR pass

Graph node `ckc-mir-passes`. A call names its target in several places: `mir/MirCall.cs` holds a `MirFunctionId Callee`,
a call through a parameter of type `Fn` is carried apart before closure conversion in `mir/ClosureConversion.cs`, and
`ir/IrCall.cs` holds a `string Symbol` beside `InRegisters`, `OnStack`, `Target` and `FloatTarget`. There is no
`CallTarget` type yet. There is no inlining pass either: no file in `mir/` or `tomir/` inlines.

- [ ] Add one `CallTarget` sum in `mir/` (a function, a closure call, a call through a parameter) and use it in
  `mir/MirCall.cs`, `tomir/CallTranslation.cs`, `mir/ClosureConversion.cs` and `proofs/CallSite.cs`.
- [ ] Carry it to `ir/IrCall.cs` so `tolir` reads one target and not a symbol beside fields.
- [ ] `scripts/test.sh` green before committing.

Inlining follows as its own commit once the sum exists:

- [ ] Add `mir/Inlining.cs` as a MIR pass of its own, run by the driver beside closure conversion and `proofs`. A cktest
  shows the inlined body in `ckc mir`.
- [ ] `scripts/test.sh` green before committing.

## 14. Every optimisation is a MIR pass of its own

Graph node `ckc-mir-passes`: monomorphization, closure conversion, inlining and folding are separate MIR passes, none in
HIR lowering or flow. Closure conversion already is one (`mir/ClosureConversion.cs`). The rest are not, and the numbers
here are out of order on purpose: this phase sits after phase 2 and keeps the number 14 so no number moves.

- Monomorphization. The checker's call graph (`checker/CallGraph.cs`) decides the instances, as
  `hir/checked/FunctionInstance.cs` says, and `tomir/MirBuilder.cs` builds each instance once as the calls reach it, in
  `tomir/FunctionNames.cs` and `tomir/FunctionState.cs`. The type parameters are replaced while the HIR is translated,
  so no MIR holds a type parameter and no pass sees a generic function.
- Known-value folding and the dead-branch rule. `checker/KnownValues.cs` decides what is known before the program runs
  and the one dead-branch rule. It is read by `checker/TypeChecker.cs`, `Scopes.cs`, `ForLoops.cs`, `Constants.cs` and
  `DecimalLiterals.cs`, and `tomir/BranchTranslation.cs` drops the dead branch while it translates.

The checker also uses known values to refuse programs, so the part that refuses stays in `checker/`. What moves is the
part that changes the program.

- [ ] Fold known values in a MIR pass of its own, `mir/Folding.cs`: constants and a dead branch are removed from the
  MIR, and `tomir/BranchTranslation.cs` translates both branches of an `if`.
- [ ] Make monomorphization a MIR pass of its own: `tomir/` translates a generic function once with its type parameters
  free, and the pass makes one function per instance the call graph names. This one is large, because the call graph,
  `FunctionInstance` and every `tomir/` translation read the concrete types today. If it cannot land as one commit with
  the gate green, split it where the gate stays green and add the parts here.
- [ ] `scripts/test.sh` green before each commit.

## 3. Split `TypeChecker` along its jobs

`checker/TypeChecker.cs` is 2330 lines and implements both `IHirExpressionVisitor<CkType>` and
`IHirStatementVisitor<bool>`. It holds the statements, the calls, the appends (`VisitAppend`), the lambdas and the
narrowing of unions in one class. Siblings such as `checker/MatchPatterns.cs` and `checker/Writes.cs` show the shape:
a job of its own, reached from the checker.

- [ ] Read the class by job and list the jobs in the commit message. Move one job at a time into a class of its own in
  `checker/`, keeping `TypeChecker` as the visitor that dispatches. This is one commit only if the gate stays green at
  the end. If the moves cannot all land together, the first commit moves the statements and the rest become phases
  here.
- [ ] `scripts/test.sh` green before committing.

## 4. One owner each

Four concepts have more than one place that decides them. Do them as four commits, in this order.

- [ ] The language items (`Int`, `Bool`, `Char`, `Unit`). The names are constants on `hir/types/IntegerType.cs`,
  `BoolType.cs`, `CharType.cs` and `UnitType.cs`, and a string `"Int"` is still written in
  `checker/RecordLiterals.cs:197`. `checker/StdlibTypes.cs:101` and `checker/Checking.cs:94` each pick them apart.
  One `LanguageItems` owner finds them in the stdlib and hands them out.
- [ ] The tail-call rule. `checker/CallGraph.cs:727` (`Replace`) marks the self-calls in tail position, and
  `tomir/RecursionTranslation.cs` with `mir/MirRecursion.cs` reads the mark. One owner decides what a tail position is.
- [ ] Finding the entry point. `driver/Project.cs:125` checks that `main` exists, `driver/CheckedProject.cs:50` finds it
  again, and `checker/Checking.cs:369` checks its result type. One owner finds it and checks it.
- [ ] Stdlib units are loaded from the stdlib folder and not listed. `driver/Stdlib.cs` names eight files in constants,
  fixes their order in `Units`, and reads `OperatorsUnit = 3` and `TypesUnit = units[1]` by position. Read the folder,
  find each unit by what it declares, and keep the one parse order that Operators.ck needs.
- [ ] `scripts/test.sh` green before each commit.

## 5. `Passing` moves into `tomir`

`hir/checked/Passing.cs` says how an `Fn` argument travels: a lambda, a function, or a parameter passed on. It decides
how arguments pass, which is a MIR job. It is used by `checker/CallGraph.cs` (lines 140, 231 to 233, 316), by
`hir/nodes/HirExpression.cs`, and by `tomir/CallTranslation.cs`, `FunctionState.cs`, `FunctionTranslation.cs` and
`RecursionTranslation.cs`. The checker uses it to follow a closure to its lambda, and the checker may not name `tomir`.
So the move splits the two jobs, and this is decided: what the checker needs to resolve a call graph stays in
`hir/checked/` under its own name, and the rule for how a word or a closure travels (`Passing.Word`) moves to `tomir/`.

- [ ] Split `Passing` and move the passing rule into `tomir/`. `scripts/check-layers.sh` shows the checker names none of
  it.
- [ ] `scripts/test.sh` green before committing.

## 6. `++` goes through Concat

`checker/TypeChecker.cs:326` (`VisitAppend`) says `++` is the operator whose trait is the stdlib's `Concat`, no impl is
delivered, and the append statement is the one place it is read. So `++` has a path of its own beside the trait. Give
`Concat` an impl in `tests/stdlib/Prelude.ck` for lists and strings, and let the append go through the trait call like
any operator.

- [ ] Deliver the `Concat` impl, route `mut xs with xs ++ [..]` through it, and delete the special path in
  `VisitAppend` and its lowering in `tomir/ListTranslation.cs`.
- [ ] `scripts/test.sh` green before committing.

## 7. `StoredOf` is reached through an interface

`checker/CheckedProgram.cs:49` defines `StoredOf`. `tomir/FunctionState.cs`, `tomir/Frame.cs`,
`tomir/LoopTranslation.cs`, `tomir/FunctionTranslation.cs` and `checker/TypeChecker.cs` all call it on the whole
`CheckedProgram`. Give the readers a small interface that holds `StoredOf` and nothing more, and pass that.

- [ ] Add the interface in `hir/checked/`, implement it on `CheckedProgram`, and change the callers above to take it.
- [ ] `scripts/test.sh` green before committing.

## 8. Delete the unused parameter of `Invariants.Hold`

`driver/Invariants.cs:33`: `Hold(Project project, Stdlib stdlib)`. Every rule in `Rules` is `(project, _)`, so `stdlib`
is read by nothing. The `Rules` tuple type carries a `Stdlib` too.

- [ ] Remove the parameter from `Hold`, from the `Rules` delegate, and from the callers in `src/CkLang.CLI/Verbs.cs:193`
  and `src/CkLang.CLI/TestRun.cs:136`.
- [ ] `scripts/test.sh` green before committing.

## 9. Dense code against NAVARONE.md

No tool finds it. Read the compiler file by file against `rules/NAVARONE.md`: a nested ternary, a condition that does
two things, a step hidden in an argument, a signature that lies about null. Fix per file. One file, one commit, until
none is left. `navarone` shows the signals of each file you touch.

- [ ] Start with the largest: `checker/TypeChecker.cs` after phase 3, then `checker/CallGraph.cs`,
  `checker/MatchPatterns.cs`, `checker/TypeResolver.cs`, `checker/KnownValues.cs`.
- [ ] `scripts/test.sh` green before each commit.

## 10. Small doc lies

- [ ] `src/CkLang.CLI/Verbs.cs:210`, the doc of `Symbols`, says it prints the refusals "the stdlib's included". The
  next sentence says that over a refused stdlib it prints nothing. Say that the refusals it prints are the program's.
- [ ] `src/CkLang.Compiler/ir/IrMachine.cs:16`, the doc on `Source`, does not say that a raise stub's lines have no
  source place. Say it.
- [ ] `scripts/test.sh` green before committing.

## 11. The proofs know a remainder of known operands

`tests/cktest/operator_division_runs.cktest` pins `E0795: 11, 44` under `# warnings`. That warning is false: a
remainder of known operands has a known result, and the proofs in `proofs/` do not carry it. Teach the proofs the
remainder, then remove the line from the test.

- [ ] Add the remainder to `proofs/RvalueFacts.cs` (and `proofs/Interval.cs` if it needs the interval step), and delete
  the `E0795: 11, 44` line from `tests/cktest/operator_division_runs.cktest`.
- [ ] `scripts/test.sh` green before committing.

## 12. A stdlib path in a refusal (waiting on the user)

Waiting. How a stdlib unit's path renders in a refusal is the user's open question: the full path or `stdlib/Crash.ck`.
The recommendation is the short form. Do not start this phase until it is decided.

Two tests pin the full path `/tests/stdlib/Crash.ck`:
`tests/cktest/stdlib_duplicate_function_reads_no_program.cktest` (line 25) and
`tests/cktest/stdlib_function_parameter_declared_twice_refuses.cktest` (line 27).

- [ ] Once decided, change the rendering where a refusal prints a unit's path, and update both tests.
- [ ] `scripts/test.sh` green before committing.

## 13. The strings corpus entry

After the foundation above. A program in `tests/corpus/strings` that takes a string, splits it on space and prints each
word, reverses a string, and more, so the string implementation is robust. It follows `tests/corpus/README.md`: a
`Strings.ck` and `Strings.ckh`, a `Main.ck` with `// returns:` and one `// prints:` line per line written, derived from
the language rules and not from a run. Today only `tests/corpus/greeting/Main.ck` uses a `String` at all.

- [ ] Write the program and let each gap it shows in the string implementation become its own phase here.
- [ ] `scripts/test.sh` green before committing.

## Branches waiting

Not phases. Committed and not landed.

- `worktree-agent-a2f555216351bcaaa` at `80df4a45`, proofs across calls. It needs a full review: its test derivations
  were written from flow output.
- `worktree-agent-ac3dd9b78ac1d3419` at `7c9c054c`, call statements and `clear` as a value, with the in-place MIR pass.
  An index in a region write matches only when both sides spell the same integer literal, which is a shortcut. The
  occupancy check is not proven away. `Type::fn()` on a type is open.
- `worktree-agent-acb38d867d28aa5cd` at `4ac07fa3`, requirements made in one place. Its new test pins a false warning
  until phase 11 lands, and it rebases after the proofs-across-calls branch.
- `machine-guard` and `nested-patterns`: one commit each, not on master. The user judges them.
