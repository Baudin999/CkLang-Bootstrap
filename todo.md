# The plan that answers the expert review

An expert review of the whole compiler found the parts that are still ugly. Every finding here was read in the code of
master 1c5391bd before it was written down. Phases are ordered by what makes the compiler most beautiful first: names
and ownership, parsing, double ownership between layers (the proofs among them), the back end, compile-time performance,
then taste. It is a path, not the end state. The next task is the one that makes the compiler most beautiful now, not
the next line here.

## How this file works

Each phase is sized to one commit with the gate green, and carries its evidence: files under `src/CkLang.Compiler/`,
lines as of master 1c5391bd. When a phase lands, delete its section and add one line under `## Done`: the number and
name in bold, one sentence of what landed, the short hash. Never renumber: a gap is correct. What a phase teaches about
a later phase goes into that later phase. A question the user has not decided goes under "Waiting on the user", and is
no plan until he has. A graph node marked "idea" below is not a decision; the phase stands on CLAUDE.md or the Laws.

## Done

Nothing yet.

## Waiting on the user

- Is "provable" part of the language, with a written rule of what the proofs must prove? Recommendation: yes, so the
  accepted programs stop depending on tuning constants. Evidence: `proofs/Starts.cs:21` `VisitsBeforeWidening = 3` and
  `:29` `RoundsDescending = 16`, justified by "the longest in the compiler tests takes 6", decide which narrowings are
  accepted; `proofs/Interval.cs:122` `Leaf` answers the whole format for `And`, `Or`, `Xor`, `BitNot` and the shifts.
  Also hangs on it: `mir/Folding.cs:129,260` removes a `MirCheckFits` over a constant that holds, after `Proving` and
  `Deciding` (`driver/Compilation.cs:78-79`), and no proof or flow line is produced, which `flow-proof-lines` (an idea)
  wants; and `proofs/FunctionProofs.cs:272` `Block` analyses and rewrites in one loop (it drops proven checks, marks
  failing claims and marks branches), while judging is already separate in `proofs/Proving.cs:33-70`.
- Is an unproven list bound refused like an unproven narrowing? Recommendation: yes; `no-runtime-raise` (an idea) points
  there. Evidence: `mir/MirExits.cs:43` `Claim` is null for `MirCheckBound`, so `proofs/Warnings.cs:49,58` and
  `Narrowings.Refuse` skip it; `proofs/StatementFacts.cs:28` builds its Proof and an unproven one is reported nowhere.
- Does the calling convention move from MIR into LIR? Recommendation: yes, before the back-end phases, as `CLAUDE.md`
  says. Evidence: `mir/MirFunction.cs:6-12` `Returns` is null for a stored result, `mir/MirCall.cs:3-10` passes the
  result pointer as first argument, `tomir/ParameterPassing.cs:17-29` passes aggregates by address,
  `mir/ClosureConversion.cs:5-14` makes captures hidden arguments.

## Names and ownership

### 20. An impl method records the trait method it answers

`hir/symbols/ImplMethodSymbol.cs:9-14` holds only `Impl` and `Method`, so every pairing is by text:
`checker/ImplSignatures.cs:36-40` (`Declared`, `Answers`) pairs by `Name.Text` and parameter count, and
`checker/TraitCalls.cs:59` searches the impl by name and argument count. The resolver's `TraitMethodSymbol` (written at
`resolve/PathNames.cs:249-252`) is itself chosen in `Member` (`:257-272`, line 265) by name alone, with
`FirstOrDefault`, ignoring arity, although `ImplSignatures.cs:38` says a name may be declared at several arities.

Rule: CLAUDE.md, HIR is where names are resolved; a later layer that pairs by spelling again is a second resolver.

- [ ] The resolver chooses the `TraitMethodSymbol` by name and arity (`resolve/PathNames.cs:265`) and records it in
      `ImplMethodSymbol`.
- [ ] `checker/ImplSignatures.cs` and `checker/TraitCalls.cs:59` read it.
- [ ] Trait fields wait: `trait-fields-are-value-parameters` (information) makes an impl answer a trait field (`impl
      Foo<Point> { bar: 3 }`), and `hir/nodes/HirTrait.cs` holds only `Methods` today. When fields are built, the impl's
      answer is paired by the same recorded symbol as a method, never by text, and a bare field name two traits share is
      refused.
- [ ] `scripts/test.sh` green before committing.

### 21. A symbol in hand is not searched by spelling

Three places hold the symbol and search by name anyway.

Rule: CLAUDE.md, HIR is where names are resolved; a symbol the resolver wrote is read, not found again.

- [ ] `checker/RecordLiterals.cs:55`: `record is RecordSymbol ? Records.Named(name.Text)` reads the symbol's own record.
- [ ] `checker/TraitCalls.cs:132`: a parameter is compared by `Name.Text` where `HirName` has a symbol slot.
- [ ] `resolve/BodyNames.cs:707`: `Declarations.Trait(written.Name.Text)` runs again on a type
      `resolve/ItemNames.cs:259` resolved.
- [ ] `scripts/test.sh` green before committing.

### 22. An impl's MIR label does not hold its source text

`hir/nodes/HirImpl.cs:13` `Written` slices the source of the trait type. It reaches `MirFunctionName.Label`
(`mir/MirFunctionName.cs:58`) through `tomir/FunctionNames.cs:78`, and from there the reports and
`emitters/x86/FrameTable.cs:34`, so `impl Area< Rect >` labels its method differently from `impl Area<Rect>`. Uniqueness
does not depend on it: `FunctionNames.cs:76-81` carries a per-module impl index. The other readers
(`checker/TraitCalls.cs:199`, `checker/TraitRoster.cs:41,67,102,177,191,193`, `checker/ImplSignatures.cs:48`,
`checker/TypeResolver.cs:540`) only build message text, and may keep it.

Rule: Law 4, declared == actual; what is declared is a trait at a type, and a symbol must not change with whitespace or
a comment.

- [ ] Label an impl from the printed resolved trait type, not the source slice.
- [ ] A cktest: `impl Area< Rect >` and `impl Area<Rect>` give the same MIR label and frame-table name.
- [ ] `scripts/test.sh` green before committing.

### 23. The stdlib never reads a project type, and one test says which side

`resolve/Declarations.cs:102` `Types(name)` takes no side and is called unfiltered from `resolve/TypeNames.cs:114` and
`resolve/PathNames.cs:82,173,450`; `resolve/ResolverState.cs:117` `Reaches` is true whenever the reader is the stdlib;
`Declarations.Named(name, side)` (`:108`) filters but only `resolve/NameResolver.cs:37` and the shadowing check use it.
Against `stdlib-blind-to-project`. A project type that shares a stdlib type's name is refused as shadowing
(`Declarations.cs:374-390` `Claim`), so the leak shows only for a name the stdlib reads and does not declare. The side
is also decided by `HirSide` (`resolve/ResolverState.cs:117`), `checker/TraitRoster.cs:28` `InProgram` over
`SourceText`, and `checker/Checking.cs:78` `StdlibTypes.Of(_hir.Stdlib, ...)`.

Rule: `stdlib-blind-to-project`; the stdlib is compiled without knowing any project.

- [ ] Filter `Types` by the reader's side and make `Reaches` say what the stdlib may reach.
- [ ] Replace `InProgram` and the `_hir.Stdlib` split with `HirSide`.
- [ ] A cktest: a stdlib body that names a type only the project declares is refused as unknown.
- [ ] `scripts/test.sh` green before committing.

### 24. A missing language item is found at the start

Three items are each one named constant in one place, spelled outside `LanguageNames`: `hir/types/ListType.cs:15`
`"List"`, `checker/TypeChecker.cs:24` `"Option"`, `checker/ArithmeticCalls.cs:30` `"IntegerBound"` (looked up at `:88`
by the unfiltered `Records.NamedData`). `hir/types/LanguageNames.cs:10-16` and `resolve/NameResolver.cs:36` require only
Int, Bool, Char and Unit, so a stdlib missing `Option` or `IntegerBound` is found late, and the lookup ignores the side.
`main` is the program's entry, named once in `checker/EntryPoint.cs:15-17`; it stays out. `Decimal` stays out too:
`widening-keeps-the-value` says the compiler knows no type by name and replaces its one special case with a stdlib
`Widen` trait, and `checker/StdlibDecimal.cs:16` is found through `checker/LanguageItems.cs:58`.

Rule: Law 4, declared == actual; the language items the compiler relies on are declared and required where names are
resolved (and `stdlib-blind-to-project` for the side).

- [ ] Move the three names into `LanguageNames`, have `NameResolver` require each, and look the item up by side.
- [ ] `scripts/test.sh` green before committing.

### 25. Effects are symbols end to end

The resolver wrote `EffectSymbol`, and the checker works in strings: `checker/Effects.cs:107` `Functions(module)` scans
every file on each call (called per operation call from `checker/Paths.cs:36`, where the provider's answering function
is found by `fn.Name.Text == member.Name.Text`; the `OperationSymbol` names the operation, and no symbol names the
answering function), `checker/Effects.cs:19-20` keys dictionaries by name, `checker/EffectRows.cs:74-83` rows are
`IReadOnlyList<string>` compared with `Contains`, and `hir/checked/Provided.cs:10` holds `string? Effect`.

Rule: CLAUDE.md, HIR is where names are resolved; the resolver's `EffectSymbol` is dropped for strings after it.

- [ ] Key `Effects` and the rows by `EffectSymbol`.
- [ ] Index the answering function per provider and operation once, and read it in `checker/Paths.cs:36`.
- [ ] `scripts/test.sh` green before committing.

### 26. The checker reads the resolver's tables

After resolution the checker finds things again by spelling: `checker/StdlibTypes.cs:20-24` five name-keyed
dictionaries, `checker/RecordSet.cs:40` `Generic(name)` matches `Head.Name.Text == name` (this phase re-keys it; phase
27 reads it), `checker/TraitRoster.cs:22` is keyed by `(string Method, int Arity)`.

Rule: CLAUDE.md, HIR is where names are resolved; the checker takes the resolver's symbols and does not rebuild its own
name tables.

- [ ] Key `StdlibTypes`, `RecordSet.Generic` and `TraitRoster` by the declaration or trait method symbol. The
      `TraitRoster` key is the trait member symbol, so a trait field of `trait-fields-are-value-parameters` (not built
      yet) is keyed the same way as a method.
- [ ] `scripts/test.sh` green before committing.

### 27. A checked type has one identity

`hir/types/DistinctType.cs:13` has a `Name` that decides equality and a `required HirDistinct Declaration` that does
not, while `hir/types/RecordType.cs:12` and `hir/types/DataType.cs:9` carry `string Declared` and
`checker/TypeResolver.cs:44` `_making` is `Dictionary<string, CkType>`. Two identity schemes. `ckc-types-by-declaration`
is an idea; today `Declarations.Claim` (`resolve/Declarations.cs:374-390`) refuses a second type of one name, so no
wrong program passes. The ground is the two schemes.

Rule: CLAUDE.md, each layer has one job and one owner per concept; one identity for a type, not a name string beside a
declaration.

- [ ] One identity, the declaration, for record, data and distinct types; `_making` keyed by it. `Instanced` (`:483`)
      reads the generics through the re-keyed `RecordSet.Generic` of phase 26.
- [ ] `scripts/test.sh` green before committing.

### 28. The resolver and the checker refuse a thing once

Rule: CLAUDE.md, each layer has one job; the resolver refuses names and the checker types, and neither repeats the
other.

- [ ] The `UnknownHelp` text is one constant: `resolve/TypeNames.cs:28` and `checker/TypeResolver.cs:27`.
- [ ] "is no type parameter here, so an arm cannot test it" is written once: `resolve/BodyNames.cs:727`,
      `checker/TypeResolver.cs:600`.
- [ ] `checker/TypeResolver.cs:507-511` (duplicate type parameters) and `:614-619` (a parameter guarded twice) re-detect
      what the resolver refused and throw a silent `ReportedRefusal`; delete them.
- [ ] An impl `where` is resolved at `resolve/ItemNames.cs:180`, read at `checker/TypeResolver.cs:538` and refused at
      `checker/ProgramItems.cs:116`: refuse it where it is resolved and delete the read.
- [ ] `scripts/test.sh` green before committing.

### 29. A type with the wrong number of arguments is refused as that

`resolve/TypeNames.cs:118-119` `Chosen` returns the first candidate when none has the written generics, so `Point<Int>`
with only a non-generic `Point` resolves to it; `checker/TypeResolver.cs:195-255` then refuses it as "the type is not
known here". The program is refused, with the wrong reason.

Rule: BUILDER.md, every refusal carries an error code that says what is wrong; this one says the wrong thing.

- [ ] `Chosen` answers none when the arity does not match; the refusal names the arity, with its error code. Both go
      through the one `Applied` rule of `applied-type-arguments-one-rule` (information), which decides count and kind,
      so a named update `C<size: n>` (`type-update-and-cut`, `trait-fields-are-value-parameters`) writes fewer arguments
      than the type declares and is no wrong count.
- [ ] A cktest for `Point<Int>` against a non-generic `Point`.
- [ ] `scripts/test.sh` green before committing.

## Parsing

### 30. A type is read by one parser

`parser/TypeParser.cs:36-55` `ParseSide` reads a type into `NamedTypeRef`; `parser/ExpressionParser.cs:411`
`ParseSegments` reads the same name into `PathSegment[]`, and HIR keeps both with `hir/nodes/HirPathSegment.cs:22,33`
`TypeIn` and `DataAndVariant` patching over it (called at `checker/MatchPatterns.cs:223,450,708`,
`checker/RecordLiterals.cs:33,73,168,183,217`). `parser/ExpressionParser.cs:442-457` `ArgumentEnd` is a lookahead copy
of `TypeParser.ParseArgument` (`:107`) that accepts only an integer or a name, so in `Foo<a + b>::make()` and `Opt<A or
B>::None` the `<` is read as a comparison; `parser/PathReader.cs:75` `NameEnd` is a peeking copy of `QualifiedTypeName`.

Rule: CLAUDE.md, the AST is what was written and each layer has one job; one written type, one reader.

- [ ] One reader for a written type, used after `:` and in a path; delete `ArgumentEnd`, `ArgumentsEnd` and `NameEnd`.
      The lookahead of `segment-args-lookahead` (information) stays: `Name<...>` reads as type arguments only when `::`
      or `(` follows the `>`, and it peeks with the one reader instead of a copy.
- [ ] The one reader takes what `TypeParser.ParseArgument` (`parser/TypeParser.cs:107-122`, `+` only) does not yet: the
      `part: value` argument (`trait-fields-are-value-parameters`, `type-update-and-cut`) and a product of sizes
      (`size-arithmetic-semiring`, `String<f * n>`) come with those features and are not part of this phase.
- [ ] Cktests for `Foo<a + b>::make()` and `Opt<A or B>::None`.
- [ ] `scripts/test.sh` green before committing.

### 31. A join with `and` or `or` has one shape

Three shapes: `parser/TypeParser.cs:18-33` `UnionTypeRef`, `Guard.Types` as `(Joiner, Type)` tuples (`:85-96`), and
`parser/ExpressionParser.cs:281-290` `MatchPattern.Joined` as `parser/ast/JoinedName.cs`. HIR holds `HirUnionType`,
`HirJoinedType`, `HirJoinedName` and `HirGuard` beside each other.

Rule: CLAUDE.md, each layer has one job; one join, one shape, in the AST and in HIR.

- [ ] One AST and one HIR node for a joined list, read by all three places.
- [ ] `scripts/test.sh` green before committing.

### 32. Law 2: no contextual keywords

`lexer/Syntax.cs:130` `Keywords` omits `And`, `Not`, `Infix`, `Prefix` and `Precedence` though the constants exist
(`:44-62`), so `let not: Int = 1;` parses (`parser/TokenCursor.cs:83` `IsName`, `parser/ExpressionParser.cs:611`).
`parser/DeclarationParser.cs:253` special-cases the `trait:` attribute and `parser/TypeParser.cs:44` reads `Fn` as a
type form only before `(`.

- [ ] Add the five words to `Keywords`; make `trait` and `Fn` keywords or plain names.
- [ ] Cktests that `let not`, `let infix` and the like are refused with an error code.
- [ ] `scripts/test.sh` green before committing.

### 33. A braceless match arm's stop stays out of a record literal

The stop passes `parser/ExpressionParser.cs:311` `ParseArm` -> `ParseNamed(stop)` -> `:381` `ParseRecord` -> `:466`
`ParseFields(stop)` -> `:469` `Parse(stop)`, and `|` is an infix operator, so `| A => P { x: a | b }` ends `a` at the
bar and fails at `Expect(CloseBrace)`. The same leak is in a write's field list at `:591`.

Rule: CLAUDE.md, the AST is what was written; a record literal inside an arm reads the same as outside it.

- [ ] A brace resets the stop inside the record literal and the write's fields.
- [ ] A cktest for `| A => P { x: a | b }`.
- [ ] `scripts/test.sh` green before committing.

### 34. The AST holds what was written

Against `hir-desugar-builder-only`: `parser/ExpressionParser.cs:262-272` `ParseField` expands a pattern field pun into a
synthetic binding (a record-literal field has no pun); `parser/ast/MatchPattern.cs` is a bag of optional parts
(`Literal`, `Path`, `Values`, `Bare`, `Joined`, `Binds`); `hir/HirBuilder.cs:493-510` `WrittenIf` reads the AST body of
`Operators.ck` by shape.

- [ ] The parser keeps the pun as written; `HirBuilder` expands it.
- [ ] `MatchPattern` becomes a closed set of pattern kinds.
- [ ] `WrittenIf` stops reading the AST body of `Operators.ck` by shape: the stdlib declares its `if` operator by one
      named form, which `HirBuilder` reads.
- [ ] `scripts/test.sh` green before committing.

### 35. The seal keeps its promise

Against `seal-holds-its-promise` ("abandon is refusal-only"): `checker/Statements.cs:64` calls `Unwrite` for every call
statement that answers Unit, and `hir/nodes/HirCallStatement.cs:27-35` abandons `Writes.Target` and `Writes.Root` in a
program that compiles; `hir/nodes/HirWriting.cs:21` reads `Slot<HirName>.Abandonable(HirPass.Check, null!)`.

- [ ] A call statement never writes the slots, so nothing is abandoned in a compiling program; delete `Unwrite` and the
      `null!`.
- [ ] `scripts/test.sh` green before committing.

### 36. A written `if` is not a tri-state

`hir/nodes/HirIf.cs:20-23` `Infix` is a `bool?` where null means a written `if`, and `Operator => Infix is not null`.

Rule: CLAUDE.md, HIR is what it means; a tri-state that stands for three node kinds is an illegal state held in a value.

- [ ] Split by kind, or an `If` origin enum, read at the sites of `HirIf.Infix`.
- [ ] `scripts/test.sh` green before committing.

### 37. A number literal's value is carried, not re-read

The lexer validates (`lexer/IntegerLiterals.cs`, `lexer/FractionLiterals.cs`, called from `lexer/CoreLexer.cs:75`) and
the token carries no value, so eight call sites in five files read the text again: `checker/TypeChecker.cs:263`,
`checker/DecimalLiterals.cs:24,36,44`, `checker/StdlibTypes.cs:85,90`, `checker/TypeResolver.cs:1008`,
`parser/OperatorTable.cs:70`.

Rule: CLAUDE.md, each layer has one job; the lexer owns the syntax of a number and nobody else parses its text.

- [ ] The token carries the value; the call sites use it and the readers are private to the lexer.
- [ ] `scripts/test.sh` green before committing.

## Ownership between layers

### 38. A tail call is marked in place by one owner

`checker/CallGraph.cs:827` `Replace` writes `HirCall.InPlace` (`hir/nodes/HirCall.cs:51`) without looking at
`PassesAnother`; `tomir/FunctionState.cs:259` `InPlace` decides again (`Callee(site).Identity.Equals(instance)`);
`checker/CallGraph.cs:739,793` `Stacks` derives it a third time. The slot reads true for a self-call that passes another
function for an `Fn` parameter, which runs another instance in a frame of its own; the doc at `FunctionState.cs:254-258`
admits it.

Rule: CLAUDE.md, each layer has one job; "runs in place" has three owners and the mark is wrong where they differ.

- [ ] `Replace` marks only calls that run in place; `FunctionState.InPlace` and `Stacks` read the mark.
- [ ] `scripts/test.sh` green before committing.

### 39. The checker owns which instances exist

`tomir/RecursionTranslation.cs:155` `Exceeds` (`Depth > Levels`) and `tomir/CallTranslation.cs:78` build the raise
instead of the instance, while `checker/CallGraph.cs:178` `Callee` builds instances of any depth and no checker file
reads `Depth`. Against `ckc-checker-owns-instances`, whose reason is that a second rule let tomir lower calls the
checker never resolved.

- [ ] The checker decides the depth rule and records the instance as exceeded; tomir lowers what it is given.
- [ ] `scripts/test.sh` green before committing.

### 40. A one-leaf stdlib body is recognised once

`checker/FloorBodies.cs:26` `Leaf` (a body that is `Floor::x<T>(params)`) and `checker/TraitCalls.cs:110` `Leaf` (one
call whose `OfList` names the first parameter) each take what the other refuses. `checker/KnownValues.cs:184` `Fold`
folds only through `checker/OperatorResolver.cs:165` `FloorLeaf`, so the verdicts and dead branches the checker knows
depend on how a stdlib body is written; this is inlining in the checker beside `mir/Inlining.cs`. Large for one reason:
the two recognisers and the fold change together.

- [ ] One recogniser; the fold stops depending on a body's spelling, or moves to a MIR pass beside `mir/Inlining.cs`.
- [ ] `scripts/test.sh` green before committing.

### 41. One unifier

`hir/types/Substitution.cs:174` `Pin` pins first-come (`??=` at `:184`) for calls (`checker/Calls.cs:308`,
`checker/OperatorResolver.cs:145`, `checker/TraitRoster.cs:58`), and `:207` `Unified` serves
`checker/TraitRoster.cs:275`. Two owners of one concept, against CLAUDE.md (each layer has one job) and BUILDER.md (no
second implementation beside the first). `ckc-checker-unification` is an idea that wants inference variables, and
`sub-10ms-compiles` warns against deep inference, so this phase only joins the two.

- [ ] One unifier for calls and the roster.
- [ ] `scripts/test.sh` green before committing.

### 42. A MIR block is a basic block

`mir/MirBlock.cs:5` says "straight-line statements, then exactly one terminator", yet `mir/MirFits.cs:19,33` `Answers`
names the block a failed check goes on at, and `mir/MirExits.cs:21-48` collects those mid-block exits from
`MirCheckFits` and a `MirLeaf` carrying `Fits`.

- [ ] A check or leaf that can fail ends its block with a terminator; update `MirExits`, the proofs and `tolir`.
- [ ] `scripts/test.sh` green before committing.

### 43. An optimisation is a MIR pass, not part of lowering

`tomir/FunctionTranslation.cs:196-204` `Let` reuses the local of a let-chain's left spine, and
`tomir/Translated.cs:96-102` `Written.Fitting` merges nested narrowing checks. `tomir/Translated.cs:114`
`Assigned.Argument` turns a `MirLoad` into a `MirLoaded`, a leaf's operand straight from memory, though CLAUDE.md says
MIR has "no address modes". That one is no MIR pass: it goes to LIR instruction selection, and with it goes the hazard
of phase 58.

Rule: CLAUDE.md, every optimisation is a MIR pass of its own, and MIR has no address modes.

- [ ] The let-chain reuse and the check merge become passes in `mir/`, run from `driver/Compilation.cs`.
- [ ] Delete `MirLoaded`; LIR instruction selection folds the load into the operand.
- [ ] `scripts/test.sh` green before committing.

### 44. A decided `is` lowers to the taken path

`mir/Folding.cs:15-17` says the MIR it reads holds no branch the checker knows is dead. `tomir/DataTranslation.cs:60-61`
`Test` emits a `MirCompare` of two constants for a decided test, which becomes a `MirBranch` that `Deciding` later cuts.

Rule: CLAUDE.md, MIR is what the program does; deciding a branch belongs to the layers before it, as Folding's doc says.

- [ ] A decided `is` lowers to the taken path with no compare.
- [ ] `scripts/test.sh` green before committing.

### 46. tomir builds each thing once

Rule: VALIDATOR.md, nothing is duplicated; each item below is one thing built twice or more.

- [ ] "Count one more" leaf: `tomir/Counting.cs:63`, `tomir/ListTranslation.cs:117,261`,
      `tomir/RecursionTranslation.cs:277`.
- [ ] Below-N guard: `tomir/Counting.cs:55`, `tomir/RecursionTranslation.cs:275`.
- [ ] `tomir/FunctionState.cs:122` `Operator` and `:153` `Floor` have the same body, differing in the slot read.
- [ ] `tomir/DataTranslation.cs:100` and `:115` `Is` both load the tag and compare it, once with `Number(variant)` and
      once with `union.Tag(side)`, beside the chain over `sides.Cases` the second adds for a union side.
- [ ] Tag number found linearly in `tomir/DataTranslation.cs:254-261` and `hir/types/UnionType.cs:51`.
- [ ] Field index by name: `tomir/StaticValues.cs:66` `Index`, `tomir/RecordTranslation.cs:124` `Field`, beside
      `hir/checked/CheckedRecord.cs:14`.
- [ ] Single-write analysis: `mir/Folding.cs:52-82` `Constants` and `proofs/Terms.cs:103` `Single`.
- [ ] `scripts/test.sh` green before committing.

### 47. A compiler fault says so

`tomir/Literals.cs:46` throws `InvalidOperationException` with a user-facing message and no "compiler bug", though it
guards a checker invariant.

Rule: CLAUDE.md, no layer throws to the user; a broken invariant is a "compiler bug" throw, never a message that reads
as a refusal.

- [ ] Make it a "compiler bug" throw.
- [ ] `scripts/test.sh` green before committing.

### 48. A claim that always fails is worded as failing

`proofs/StatementFacts.cs:49-58` computes `Refutes`, `proofs/Proof.cs:51` `Fails` needs `Answered`, and
`proofs/Warnings.cs` `Warn` (about lines 97-125) never reads `Refutes`: an unanswered claim that no value meets is
worded "may overflow", "may be 0", "may lie outside 0 to N". Only `proofs/Narrowings.cs` (about line 58) says "never
fits". Against `known-raise-refused` (an idea). Commits dfdc24fa and 7fac339c cut answered failing claims and did not
touch this wording.

- [ ] `Warn` words a refuted claim as failing, with a cktest for a division by zero and an overflow.
- [ ] `scripts/test.sh` green before committing.

### 49. The proofs do not clip silently

`proofs/RvalueFacts.cs:47` answers an unclaimed sum clipped to its format (`answers.Meet(Interval.Of(leaf.At))`), where
`proofs/Facts.cs` `Write` (about lines 113-123) throws "compiler bug" for a write outside its type.

Rule: BUILDER.md, no shortcuts; the clip hides a broken invariant that the other paths report.

- [ ] The same refusal in both, or the sum carries a claim.
- [ ] `scripts/test.sh` green before committing.

## Back end

### 52. A frame is exactly its bytes

`layout/LayoutRules.cs:129` rounds a frame up to the alignment of its most aligned part, so an 8-byte and a 1-byte slot
give 16; `emitters/x86/X86Emitter.cs:11` says "a frame is exactly its bytes", and `driver/LayoutReport.cs:168` reports
`frame.Alignment` in `ckc memory` though the real `rsp` is not aligned to it. Against `ckc-frame-without-padding` and
Law 4 (declared == actual).

- [ ] Frames carry no slack: a frame is exactly its bytes, and `ckc memory` reports the alignment the real `rsp` has.
- [ ] `scripts/test.sh` green before committing.

### 53. Layout owns every offset

`ir/IrFrame.cs:34,42-50,64` (`Stored`, `StackBytes`, `Reserved`, `Home`) and `tolir/CallWords.cs:35` compute offsets
outside `layout/`; `scripts/check-owners.sh` `LAYOUT_SIGNALS` match only `LayoutRules`, `AlignUp`, `new <LayoutType>`
and `IrFrame` construction, so the arithmetic goes unseen. `tolir/RootEntry.cs:44` is a second caller of `Layouts.Frame`
without the reach refusal of `tolir/FunctionLowering.cs:74`.

Rule: CLAUDE.md, `layout/` is the one owner of sizes, alignments, offsets and strides.

- [ ] Move the offsets into `layout/`; teach `check-owners.sh` the arithmetic; one frame caller.
- [ ] `scripts/test.sh` green before committing.

### 54. Floats are selected where words are

`tolir/LirBuilder.cs:59,73`: words are allocated, then `MachineSelection.Of` selects; `tolir/FloatSelection.cs:20,23,26`
hard-wires `Xmm0` and `Xmm1` during lowering, before allocation; `tolir/TerminatorLowering.cs:42-44` sends a float
branch through a word temporary compared `NotEqual` to 0.

Rule: CLAUDE.md, LIR does instruction selection and register allocation as one job; words and floats take two paths in
two orders (BUILDER.md, no second implementation).

- [ ] Float instruction selection after allocation, with a float compare-and-branch.
- [ ] `scripts/test.sh` green before committing.

### 55. Registers by liveness

Large for one reason: allocation and its consumers change together. `tolir/RegisterAllocation.cs:22` ranks slots by use
count and gives each a register for the whole function, with no liveness or interference; `ir/IrRegisters.cs:27` `Words`
is six callee-saved registers (`Rbx`, `Rbp`, `R12`-`R15`); `ir/IrRegister.cs` has no `R10` or `R11`, and `ck_syscall`
clobbering them is only in a doc. `register-law` says numbers live in registers and the image is their spill home.

- [ ] Allocate by live range; model `R10` and `R11`.
- [ ] `scripts/test.sh` green before committing.

### 56. Better code for the same program

Rule: CLAUDE.md goal, a compiler that expert compiler engineers are proud of; the same program in fewer, shorter
instructions.

- [ ] `tolir/LeafSelection.cs:186,207`: `mov $0` where `xor` is used at `tolir/InstructionSelection.cs:300-314`.
- [ ] `tolir/LeafSelection.cs:241-253` `Extend`: `shl` then `shr`/`sar` by `64 - bits` where `movsx` or `movzx` do.
- [ ] `tolir/InstructionSelection.cs:86-95` `VisitCheckFits`: two compare-and-jump pairs where a bias and one unsigned
      compare do.
- [ ] `scripts/test.sh` green before committing.

### 57. The target ISA level is stated

`tolir/InstructionSelection.cs:343` emits `tzcnt` and `emitters/x86/MachinePrinter.cs:21` prints it; neither source nor
`CLAUDE.md` names the ISA level that has it (BMI1).

Rule: Law 4, declared == actual; an instruction the target must have is a target the compiler declares.

- [ ] State the level in `CLAUDE.md` and in the emitter, or select `bsf` below it.
- [ ] `scripts/test.sh` green before committing.

### 58. The call-argument scratch is asserted

Latent. `tolir/TerminatorSelection.cs:71` loads `rdi`, `rsi`, `rdx` in order while `tolir/SlotOperands.cs:22,28` use
`Rsi` and `Rdx` as address scratch; the doc at `:18-19` claims an argument that reads a place is read first, and nothing
asserts it. Today `tomir/Translated.cs:114` builds `MirLoaded` only for a leaf operand, so no place reaches a call
argument.

Rule: NAVARONE rule 2, the glance is true; a doc claims safety that nothing asserts. The hazard comes from `MirLoaded`,
which phase 43 deletes; this phase then asserts the rule in selection.

- [ ] Assert at selection that a call argument is no place, or select it safely.
- [ ] `scripts/test.sh` green before committing.

## Compile-time performance

### 59. A known value is folded once

`checker/KnownValues.cs:160` `VisitName` is `Named.Held(name, phase)?.Accept(this)`, and `Fold` (about line 185) accepts
each argument again, with no cache (`checker/Named.cs:119`; only `_dead` and `_byInstance` are cached): `let b = a + a;
let c = b + b; …` is exponential in the let depth. Also `:289`, `:646`, `:679`. Against `sub-10ms-compiles`.

- [ ] Cache the folded value per let and phase; a cktest with a deep let chain.
- [ ] `scripts/test.sh` green before committing.

### 60. The call graph is explored once

`checker/CallGraph.cs:306-314` `Reach` loops while `_sites.Count > before` and calls `Explore` (`:418`) every round,
which rebuilds the graph; `:533-558` `RequireEnds` runs a BFS from each instance.

Rule: `sub-10ms-compiles`, a compile stays under 10 ms; a graph rebuilt each round does not.

- [ ] Explore only the new instances each round; one pass for the ends.
- [ ] `scripts/test.sh` green before committing.

## Taste and dead code

### 45. Lowering has no side effect inside LINQ

`tomir/FunctionTranslation.cs:531-532` `InOrder` emits MIR inside `Select`; `tomir/RecordTranslation.cs:54,68` `Held`
stores inside `Select`; `tomir/RecursionTranslation.cs:264` assigns `_homes[parameter]` inside a ternary;
`tolir/LirBuilder.cs:24-25,47-57` lowers and calls `lowering.Take()` inside `Select`. NAVARONE rules 2 and 3.

Rule: NAVARONE rules 2 and 3, the glance is true and one line does one thing.

- [ ] Each becomes a loop of plain statements.
- [ ] `scripts/test.sh` green before committing.

### 51. `Edges` is plain

`proofs/Edges.cs:147-152` `Apart` is word for word the bad example in `NAVARONE.md` (rule 5); `:29-44` chains
`facts.Narrow(…) && facts.Narrow(…)` in the `reachable` switch expression, so a false first narrow skips the second
(harmless today, because the point is already unreachable; rules 2 and 3).

Rule: NAVARONE rules 5, 2 and 3, no nested ternary, the glance is true, one line does one thing.

- [ ] `Apart` as guards and statements; the two narrows as two statements.
- [ ] `scripts/test.sh` green before committing.

### 61. `Ends` is deleted

`hir/nodes/HirIfStatement.cs:13` and `hir/nodes/HirMatchStatement.cs:13` declare `Ends`;
`hir/HirBuilder.cs:265,271,329,331` and `hir/nodes/HirCollect.cs:11` write it; nothing in `src/` reads it.

Rule: BUILDER.md, delete before you add; a property written and read nowhere.

- [ ] Delete the property, its argument and its doc.
- [ ] `scripts/test.sh` green before committing.

### 62. `ConstantReads` uses `Cycles`

`checker/ConstantReads.cs:46-70` hand-rolls Tarjan (`_index`, `_low`, `_open`, `_component`); `foundation/Cycles.cs:15`
`Cycles.Of<T>(nodes, next)` is the same algorithm, and `HirConst` is a reference type.

Rule: VALIDATOR.md, nothing is duplicated; `foundation/` is the vocabulary every layer shares.

- [ ] Call `Cycles.Of` with `Reads`; delete the hand-rolled walk.
- [ ] `scripts/test.sh` green before committing.

### 63. Checker and HIR read plainly

NAVARONE rules 5 and 3: `checker/CheckedProgram.cs:84`, `checker/Checking.cs:186`, `checker/TypeParameters.cs:93-95`,
`checker/Narrowing.cs:32-33`, `checker/FloorBodies.cs:106-108`.

- [ ] Each as guards and named steps. Run `navarone` and answer every signal of the code touched.
- [ ] `scripts/test.sh` green before committing.

### 64. The parser reads plainly

NAVARONE rules 2, 3 and 5: `parser/ExpressionParser.cs:159` (nested ternary on `elseWord`); `:530` `else if (Parse() is
var expression && …)` hides the parse step in a condition; `parser/TokenCursor.cs:75` `depth += Peek(ahead).Is(open) ? 1
: Peek(ahead).Is(close) ? -1 : 0` is maths on a nested ternary.

- [ ] Each as guards and named steps. Run `navarone` and answer every signal of the code touched.
- [ ] `scripts/test.sh` green before committing.

### 65. The proofs and tolir read plainly

NAVARONE rules 2, 3 and 5: `proofs/Interval.cs:81-84` `WithoutZero` (four-way ternary chain);
`proofs/LoopHead.cs:39-41,53-57` (crammed `&&` in a ternary lambda, nested ternary);
`tolir/StatementLowering.cs:20,24,95` hide an emit in `|| Emitted(compare)`.

- [ ] Each as guards and named steps. Run `navarone` and answer every signal of the code touched.
- [ ] `scripts/test.sh` green before committing.
