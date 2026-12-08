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
  the stdlib. 4a4bcf79
- **13. Small doc lies**: the doc of `Symbols` says its refusals are the program's, the doc of
  `IrMachine.Source` says a raise stub has no source place, and `CLAUDE.md` says master holds the C# compiler and work
  lands on master. 0629fe22
- **7. One owner of finding the entry point**: `checker/EntryPoint.cs` finds `main` and checks its result
  type, and `Project`, `CheckedProject` and `Checking` ask it. 7e0e4e1f
- **8. Stdlib units are loaded from the folder**: `Stdlib.Load` reads every file of the folder and finds Operators and
  Types by the module each declares, with Operators parsed first. 40df9f98
- **18. A stdlib path in a refusal**: a stdlib unit goes by `stdlib/Crash.ck` in a refusal, whatever directory it was
  read from; a program's files keep their names. 40df9f98
- **5. One owner of the language items**: `LanguageItems` finds the stdlib's `Int`, `Bool`, `Char` and `Unit` once and the
  checked program hands them out, `LanguageNames` holds the only spelling of their names, and the resolver requires all four. 36d9c7f9
- **10. `StoredOf` is not a ternary chain**: `CheckedProgram.StoredOf` is guards that return, one `if` per local kind,
  and the throw last.
- **9. `Passing.Word` moves into `tomir`**: `tomir/ParameterPassing.cs` owns how a parameter of a type passes, whether it
  takes a word of its call and whether its value passes as a scalar word or an address; the cases of `Passing` stay in
  `hir/checked/`.
- **6. One owner of the tail-call rule**: `hir/TailPositions.cs` says what a tail position is, the checker marks the
  self-calls there in place, and `tomir` asks the same rule instead of walking `if` and `match` a second time.
- **16. `++` is Concat**: `a ++ b` of a `List<T, n>` and a `List<T, m>` makes a new `List<T, n + m>` through the
  stdlib's `Concat` impl, each slot where it was, and changes neither list; `append` is what phase 16 below keeps.
- **2. Inlining is a MIR pass of its own**: `mir/Inlining.cs` runs after the proofs, on the proven program, and
  inlines a call of a callee called from one place or of a small leaf, never of an instance of a root, a recursion or
  an effect's operation, and nothing into a caller that recurses; each copy carries the call's id beside its own, and
  a compiler test runs without the optimisations unless it asks with `# optimised`.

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

An optimisation runs after the proofs, on the proven program, in `Compilation.Lower` beside inlining: the proofs check
the program as written, so an optimisation never changes what the compiler tells the user.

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

## 16. `append` fills free slots, or answers `CollectionFull`

Graph nodes `list-concat-and-append`, `functional-error-in-union` and `error-trait`. `++` is Concat already, through
the stdlib's impl. What is left: `mut xs with xs ++ [a]` is still `HirAppend` (`hir/HirBuilder.cs`), checked by
`VisitAppend` in `checker/TypeChecker.cs` and lowered by `ListTranslation.Append`, which raises on a full list.

- [ ] The stdlib gets `trait Error<E> { fn hint(e: E) -> String }`, `record CollectionFull { free: Int, needed: Int }`
  with its `impl Error`, and an `impl Error<IntegerBound>`; fix the comment in `Types.ck` that says no Error trait
  exists.
- [ ] `xs.append(ys)` is a list leaf beside `cleared`: it writes the filled items of ys into the free slots of xs, the
  first empty one first, and answers `Unit or CollectionFull`. When the items do not all fit it writes nothing and
  answers the error. It is a call that writes its list, so it stands in a region of that list, `mut xs { match
  xs.append(ys) { | Unit => … | CollectionFull => … } }`; a dropped result is refused as any call statement's is.
- [ ] Delete `HirAppend`, `HirBuilder`'s special case for `++`, `VisitAppend` and `Writes.RequireWritten`, and rewrite
  every corpus program, cktest and stdlib use of the in-place `++` to `append`. Todo, OrderBook, Sorting and the
  stdlib's `Show` for `List<byte, n>` match `CollectionFull` and do what the program means; their crash tests become
  tests that the error comes back and the list is unchanged.
- [ ] Cktests: a full list answers `CollectionFull` with the right `free` and `needed` and is unchanged in memory; a
  partial fit writes nothing; a dropped append result is refused.
- [ ] `scripts/test.sh` green before committing.

## 19. A coerced record passed straight as an argument crashes `tomir`

`east((Point { x: 0, y: 0 })::<Place>, 1)`, with `newtype Place = Point` and `fn east(p: Place, by: Int) -> Place` as
in `tests/cktest/newtype_over_a_record_runs.cktest`, crashes the compiler: `tomir/FunctionTranslation.cs:401`,
`VisitRecord`, throws "HirRecord is translated as a word, and it is no scalar", reached from
`StoredTranslation.Kept` through `CallTranslation.Argument` and `FunctionTranslation.Converted` at line 569. The same
record bound to a local first, `let home: Place = (Point { x: 1, y: 2 })::<Place>; east(home, 40)`, runs.

- [ ] A coercion of a record literal passed as an argument is stored as the record it is, as the local's is.
- [ ] A cktest passes `(Point { .. })::<Place>` straight to `east` and pins the frame `east` returns.
- [ ] `scripts/test.sh` green before committing.

## Branches waiting

Not phases. Committed and not landed.

- `worktree-agent-a2f555216351bcaaa` at `80df4a45`, proofs across calls. It needs a full review: its test derivations
  were written from flow output.
- `worktree-agent-ac3dd9b78ac1d3419` at `7c9c054c`, call statements and `clear` as a value, with the in-place MIR pass.
  An index in a region write matches only when both sides spell the same integer literal, which is a shortcut. The
  occupancy check is not proven away. `Type::fn()` on a type is open.
- `machine-guard` and `nested-patterns`: one commit each, not on master. The user judges them.
