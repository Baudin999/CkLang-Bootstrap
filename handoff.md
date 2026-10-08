  # Handoff: the rewrite of ckc, 2026-10-07 evening

  Read this, then walk the graph: `brain walk project:cka-violations-are-ours`, `project:name-table`,
  `project:type-facts-and-visitors`, `project:item-visitor`, `project:data-type-structural-identity`.
  Rulings are in the graph in the owner's words (`--named-by user`); the brain's own calls are `claude`.

  ## First thing tomorrow: the 22 cka violations go

  The owner, in his words: "I am not handling those, I am handling cka so that it's better." The violations are
  ours. He is improving the tool, so:

  1. Run the gate once (`scripts/test.sh`) with his latest `~/.cargo/bin/cka`. The count may have moved overnight.
     Work from what it reports, not from the list below.
  2. Send one worker per group below, each followed by the read-only reviewer, until cka is green.
  3. Rule that still holds: a gate that pushes code into a worse shape is a tool bug. If a finding can only be
     cleared by contorting code, it goes to the owner as a cka report, never into the code, never into a looser
     `src/architecture.toml`.
  4. When cka is green, merge `visitors` into `rewrite` (74 commits ahead today).

  The 22 at the end of today, in groups:

  - **scattered-concept, AST shapes asked across checker files (9).** `NameExpression` in 7 checker files, plus
    `NamedValue`/`OperatorDecl`; `PathExpression`, `FieldExpression`, `CallExpression`, `ParenExpression`,
    `LetStatement`, `Parameter`. Most ask one question in several places: what does this expression name, which
    place or path is it. That concept wants one home (Places, RecordLiterals, OperatorResolver, CallGraph,
    TypeChecker all ask it). Start here: `NameExpression` at 7 is the biggest.
  - **scattered-concept `FnDecl` (1).** `CallGraph.Named(..) is FnDecl`, `_scopes.Bound(name) is FnDecl`: what a
    name means. Set aside today as its own question (`project:item-sort-in-ast`); it belongs with the group above.
  - **scattered-concept `IntegerType` (2).** Checker 3 (KnownValues, ListType.HoldsText, TypeChecker coercion and
    binary checks), lowering 2 (LeafLowering, Words). Two reviewers judged these real narrowing; `Coerce` and
    `Words.Convert` compare two types at once. Look for the honest home first; if there is none, it is a cka report.
  - **data-clumps (9).** 6 AST constructors (DeclarationParser, ExpressionParser) and 3 judged false positives by a
    reviewer (`project:clumps-false-positive-confirmed`): `{TokenCursor, TypeParser}`, `{CkType, Variants}`,
    `{Operators, Names}`. The owner ruled AST clumps grammar (`project:name-real-clumps`). Expect his improved cka
    to drop these; whatever stays goes to him, not into the code.
  - **change-coupling (2).** `MatchPatterns.cs` with `MatchPattern.cs`; `X86Names.cs` with
    `IIrInstructionVisitor.cs`/`IrRaiseKind.cs`. Ask whether the pair is one concept split across layers.

  ## Where the code is

  - Branch `visitors` holds today's and yesterday's work on top of `rewrite`. NOT merged.
  - Gate on `visitors`: build, layers, owners, round trip and all 172 cktests green; cka red with 22 (from 36 this
    morning).

  ## Delivered today (all on `visitors`, each reviewed)

  - **Lowering's names** (885bb049, fd3104cb): a name is function plus name, `double_n`, `main_xs`; a function open
    twice adds the depth, `add_x#2`. One `NameTable` says what each name means; no context save and restore.
    CallScope, ParameterRead and `_captured` are gone. Substitution untouched (owner: "that's where the real speed
    comes from").
  - **Type facts** (a94f93f0, 1ac11f32): no flag on `CkType`; per-kind work through `ICkTypeVisitor`; the scalar fact
    lives in layout; `RecordOf` beside `DataOf`.
  - **Named groups** (cd028813, 90c54b20, a4d663c9, 96177a26): `EmitTarget` owns the one writer and the operands,
    Addresses folded in; `CheckerState(program, scopes)`.
  - **Items** (b5d61f8c, 9f0f35ec): `IItemVisitor`, `SourceFile.Kinds` sorts once in the AST. Checking stays in
    source order (owner: "brilliant"), and no visit is empty: refused kinds throw as unreachable, declared kinds
    assert their earlier pass resolved them.
  - **Names only print** (c1ec0aea, d3aad5bf, 5f3be5b7, 1ea390d8): a list alias takes the alias name; text is the
    byte element, not the name `String`; a generic instance is its declaration plus its types, so `Option<Int>` is
    `Option<i64>` (a real bug, older than today, pinned by `data_generic_instance_is_its_types`).

  ## Recorded, not slices

  - Variant records named by printed path are sound only while type names are program-global: a precondition for
    module-scoped aliases (`project:variant-path-identity-precondition`).
  - `rec<N>` will add depth to names (`project:rec-adds-depth`); the table already keys on depth.
  - `ckc memory Option<i64>` misses an instance first written `Option<Int>`: the subject is a raw string.
  - A variant prints as its instance was first written (`project:variant-printed-first-written`).
  - cka blind spots seen today: a static loop over a local visitor scores low lcom4; the wildcard-arm rule pushed
    `ListType.ToString` into a ternary chain.

  ## After cka and the merge

  The owner's order: generic guards (`where T is …`), the integrity check, then `reading_files`. Ruled but not built:
  `project:imperative-regions`, `project:multi-field-update`, `project:value-parameter-marked`,
  `project:lossy-is-named`, `project:recursion-allowed`, `project:formal-proofs`. Ask the owner before deciding
  anything about the language.

  ## How we work

  - One worker at a time (dying CPU), a narrow prompt carrying the area's past and the rulings; it stops on design
    questions. Verify its commits before telling the owner.
  - After each slice a fresh read-only reviewer: implemented twice? what can go? well structured and beautiful? Its
    findings are the next slice. Reviewers run the gate once, output to a file, never through `tail`.
  - Every gate is an error. A warning is not a gate.
