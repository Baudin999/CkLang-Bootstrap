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
  stdlib's `Concat` impl, each slot where it was, and changes neither list.
- **2. Inlining is a MIR pass of its own**: `mir/Inlining.cs` runs after the proofs, on the proven program, and
  inlines a call of a callee called from one place or of a small leaf, never of an instance of a root, a recursion or
  an effect's operation, and nothing into a caller that recurses; each copy carries the call's id beside its own, and
  a compiler test runs without the optimisations unless it asks with `# optimised`.
- **3. Folding is a MIR pass of its own**: `mir/Folding.cs` runs after inlining, on the proven program, and folds
  what only the MIR knows, a local written once with a constant, a leaf over constants and a branch on two constants,
  so a callee's branch on a constant its caller passes leaves the caller's copy; tomir keeps the checker's whole
  dead-branch rule, since a dead branch is no code in the language, and `FloorOperations.Fold` is the one fold of an
  operation, which the checker and the pass share.
- **15. The strings corpus entry**: `tests/corpus/strings` splits a text on spaces, reverses it, counts a byte, compares,
  joins with `++` and appends into a string with room and one without, and it showed no gap to fix.
- **16. `append` fills free slots, or answers `CollectionFull`**: `xs.append(ys)` is a list leaf that writes xs in place
  in a region, the first empty slot first, or writes nothing and answers `CollectionFull { free, needed }`, an error
  through the stdlib's `trait Error`. `HirAppend` and the in-place `++` are gone.
- **19. A coerced record passed straight as an argument**: `StoredTranslation.Resolved` copies the value as written, so
  a newtype coercion of a record literal is stored as the record it is, in an argument and in a match subject as in a
  local; a field, a list element and a call's coerced tail value already ran, and a cktest pins each.
  56153076
- **A slot read in its own write is an Option**: `xs[i]` in the write of `xs[i]` answers `Option<T>` like every read of
  a slot, so `mut xs[1] with xs[1] / 2` is refused and a program matches; `HirIndex.Held` and `ReadEmptySlot` are gone.
- **4. `TypeChecker` split along its jobs**: `TypeChecker` stays the visitor that dispatches, and its jobs are classes
  of their own in `checker/`: `Statements`, `Choices` for `if` and `match`, `Calls`, `Lambdas`, `NarrowingRule` and
  `Bounds`; the write-place checks joined `Writes`, the answered claims `ArithmeticCalls`, and every job writes a type
  through `CheckerState`. ac297739..8f06247e

## 20. `::<T>` coercions leave TypeChecker

`checker/TypeChecker.cs` still holds what a written `::<T>` converts: `Coerce`, `Joins`, `Rebound`, `RequirePackage`,
`Coerces` and `LossyHelp`, about 190 lines with one reason to change, the coercion rules. The mismatch refusals of
`RequireExpected` share `Represented` and `Converted` with them, so those help texts move with the coercions and the
expectation asks for them.

- [ ] Move them into `checker/Coercions.cs`, reached from `TypeChecker.VisitCoercion` as the other jobs are.
- [ ] `scripts/test.sh` green before committing.

## 12. Dense code against NAVARONE.md

No tool finds it. Read the compiler file by file against `~/.claude/rules/NAVARONE.md`, which lives outside the repo:
a nested ternary, a condition that does two things, a step hidden in an argument, a signature that lies about null. Fix
per file. One file, one commit, until none is left. `navarone` shows the signals of each file you touch.

- [ ] Start with the classes phase 4 split out of `TypeChecker`, densest first: `checker/Calls.cs`, whose
  `FitArguments` pins and fits in one method, `checker/Choices.cs`, whose `Arms` narrows each arm inline,
  `checker/Statements.cs`, `checker/NarrowingRule.cs` and `checker/Lambdas.cs`, then `checker/TypeChecker.cs` itself.
  Then `checker/CallGraph.cs`, `checker/MatchPatterns.cs`, `checker/TypeResolver.cs`, `checker/KnownValues.cs`.
- [ ] `scripts/test.sh` green before each commit.

## Branches waiting

Not phases. Committed and not landed.

- `worktree-agent-a2f555216351bcaaa` at `80df4a45`, proofs across calls. It needs a full review: its test derivations
  were written from flow output.
- `worktree-agent-ac3dd9b78ac1d3419` at `7c9c054c`, call statements and `clear` as a value, with the in-place MIR pass.
  An index in a region write matches only when both sides spell the same integer literal, which is a shortcut. The
  occupancy check is not proven away. `Type::fn()` on a type is open.
- `machine-guard` and `nested-patterns`: one commit each, not on master. The user judges them.
