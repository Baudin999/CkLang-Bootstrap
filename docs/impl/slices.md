# Implementation slices

The CkLang compiler is built one **slice** at a time: a small, end-to-end vertical unit of work that lands a coherent piece of the pipeline (a new token shape, a new production, a new diagnostic family) together with its tests and its doc updates. A slice is the unit at which the codebase moves from "doesn't have X" to "has X with gates", in a single PR.

Numbering is global across stages, not per-stage. Slices run in the order they were landed; the lexer and parser interleave at the beginning, then later slices stay inside the production they extend.

This file is the index. Each row links to the **impl doc** that describes the slice's mechanics and to the **design doc(s)** the slice realizes. The cascade rule (parser slices 10+) is locked in [03-parser.md](03-parser.md#expression-parsing): `expressions → blocks → statements → patterns → match → catch / defer / return / assert → for`. Out-of-cascade work (declarations, lambdas, literals, blocked items) lands as its own slices in parallel.

## Status legend

| Symbol | Meaning |
|---|---|
| ✅ | Landed in `master` |
| ⏳ | In progress on a working branch |
| ⬜ | Not yet started; design is locked |
| 🚫 | Blocked on an open design item |

## Done

| # | Title | Status | Impl doc | Design doc(s) |
|---|---|---|---|---|
| 1 | Lexer foundation — spans, diagnostics, `.cktest` harness | ✅ | [02-lexer.md](02-lexer.md) | [../syntax.md](../syntax.md) |
| 2 | Lexer — comments, keywords, literals, error codes | ✅ | [02-lexer.md](02-lexer.md) · [Diagnostic codes](02-lexer.md#diagnostic-codes) | [../syntax.md](../syntax.md) |
| 3 | Parser bootstrap — custom CST + `ModuleHeader` | ✅ | [03-parser.md](03-parser.md#cst-shape) | [../modules.md](../modules.md) |
| 4 | Lexer extensions — hex/bin/oct ints, underscore separators, real-program fixtures | ✅ | [02-lexer.md · Number literals](02-lexer.md#number-literals) | [../syntax.md](../syntax.md) |
| 5 | Top-level item loop + `RecordDecl` + minimal `TypeExpr` | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../records.md](../records.md) · [../syntax.md](../syntax.md) |
| 6 | `DataDecl` + bare / positional / named-field variants | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../types.md](../types.md) |
| 7 | `FnDecl` signature + brace-balanced placeholder `Block` body | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../syntax.md#function-declaration-rules](../syntax.md#function-declaration-rules) · [../effects.md](../effects.md) |
| 8 | `TraitDecl` + `TraitMethod` (no privileged `Self`) | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../traits.md](../traits.md) |
| 9 | `ImplDecl` — unified `<TypeArgs>` form | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../traits.md](../traits.md) |
| 10 | Pratt expression core — literals, paths, calls, members, unary, binary | ✅ | [03-parser.md · Slice 10](03-parser.md#slice-10-locked-surface) | [../syntax.md](../syntax.md) |
| 11 | Blocks — wired expressions into `Block`, added `Block` as primary | ✅ | [03-parser.md · Slice 11](03-parser.md#slice-11-blocks) | [../syntax.md](../syntax.md) |
| 12 | Statements — `LetStmt`, `ExprStmt`, `;` terminator | ✅ | [03-parser.md · Slice 12](03-parser.md#slice-12-statements) | [../syntax.md#statements](../syntax.md#statements) |
| 13 | Patterns — literal / ident / wildcard / list / record / sum-variant / type-asserting | ✅ | [03-parser.md · Slice 13](03-parser.md#slice-13-patterns) | [../syntax.md#list-patterns](../syntax.md#list-patterns) · [../records.md](../records.md) |
| 14 | `MatchExpr` + `MatchArm` + `when` guard | ✅ | [03-parser.md · Slice 14](03-parser.md#slice-14-match) | [../syntax.md#pattern-guards-with-when](../syntax.md#pattern-guards-with-when) · [../syntax.md](../syntax.md) (match arms in worked examples) |
| 15 | `catch` / `defer` / `return` statements (an `assert` statement landed here too, since retired) | ✅ | [03-parser.md · Slice 15](03-parser.md#slice-15-catch--defer--return) | [../errors.md](../errors.md) · [../assert.md](../assert.md) · [../principles.md](../principles.md) |
| 16 | `for` loop — closes the parser cascade | ✅ | [03-parser.md · Slice 16](03-parser.md#slice-16-for) | [../syntax.md#loops](../syntax.md#loops) |
| 17 | Lambda expressions (`=>` bodies) — primary slot | ✅ | [03-parser.md · Slice 17](03-parser.md#slice-17-lambda) | [../syntax.md#lambda-syntax](../syntax.md#lambda-syntax) |
| 18 | List literals (`[a, b, c]`, `[]`) — mirrors slice 13 list patterns | ✅ | [03-parser.md · Slice 18](03-parser.md#slice-18-list-literals) | [../syntax.md#list-patterns](../syntax.md#list-patterns) (construction mirrors patterns) |
| 19 | Record literals (`R { x: 1, y: 2 }`) — conditional `{` postfix, lookahead-disambiguated | ✅ | [03-parser.md · Slice 19](03-parser.md#slice-19-record-literals) | [../records.md](../records.md) |
| 20 | Indexing (`expr[i]`) — postfix slot alongside `.` and `(...)` | ✅ | [03-parser.md · Slice 20](03-parser.md#slice-20-indexing) | [../syntax.md](../syntax.md) |
| 21 | `if` / `else` as expression — primary slot, value-producing | ✅ | [03-parser.md · Slice 21](03-parser.md#slice-21-if--else) | [../syntax.md](../syntax.md) |
| 22 | `while` as expression — primary slot, returns `Unit` | ✅ | [03-parser.md · Slice 22](03-parser.md#slice-22-while) | [../syntax.md](../syntax.md) |
| 23 | Range expressions (`a..b`, `a..=b`) — infix at the post-arithmetic tier | ✅ | [03-parser.md · Slice 23](03-parser.md#slice-23-range-expressions) | [../syntax.md](../syntax.md) |
| 24 | Turbofish in value position (`::<T>`) — disambiguates `<` from comparison | ✅ | [03-parser.md · Path expressions vs turbofish](03-parser.md#path-expressions-vs-turbofish) | [../syntax.md#disambiguating--from-comparison](../syntax.md#disambiguating--from-comparison) |
| 25 | `ConstDecl` — module-level `const NAME: T = expr;` | ✅ | [03-parser.md · Slice 25](03-parser.md#slice-25-const-declarations) | [../modules.md](../modules.md) |
| 26 | `EffectDecl` — effect declarations (operation signatures); `test { }` mock block deferred to slice 27 | ✅ | [03-parser.md · Slice 26](03-parser.md#slice-26-effect-declarations) | [../effects.md](../effects.md) |
| 27 | `TestDecl` — top-level `test fn` + bundled `test { }` mock blocks (`state` / `fn` / `seed fn`) | ✅ | [03-parser.md · Slice 27](03-parser.md#slice-27-test-declarations-and-mock-blocks) | [../effects.md](../effects.md) (test-block contract) |
| 28 | `ProvidesClause` — `mod X provides Effect` provider modules, as a **header clause** (not a nested block) | ✅ | [03-parser.md · Slice 28](03-parser.md#slice-28-provider-module-header-provides-clause) | [../modules.md](../modules.md) · [../effects.md](../effects.md) |
| 29 | `ActorDecl` — actor blocks: `const` / `spawn` / `receive` / `state` / `despawn` / `test` / `http` / `fn` slots (no `uses` — see note) | ✅ | [03-parser.md · Slice 29](03-parser.md#slice-29-actor-declarations) | [../actors.md](../actors.md) |
| 30 | `seed` keyword promotion — `ck_lex` adds the `Seed` keyword; `parse_test_block_body` drops the `Ident fn` lookahead and dispatches on `at(Seed)`. CST shape unchanged (`SyntaxKind::SeedFn` wrapping `FnDecl`); no new diagnostic codes. Global slice #43. | ✅ | [03-parser.md · Slice 30](03-parser.md#slice-30-seed-keyword-promotion) | [../effects.md](../effects.md) (test-block contract) |
| 40 | Lambda parameter annotations — extends slice 17's `LambdaParam` with a **mandatory** `: TypeExpr`; adds E0112 (lambda params are annotated, never inferred) | ✅ | [03-parser.md · Slice 17](03-parser.md#slice-17-lambda) | [../syntax.md#lambda-syntax](../syntax.md#lambda-syntax) · [type-system/inference.md](type-system/inference.md) |

Lambda parameter annotations is **#40**, not the #32 it landed as on its own branch: that branch forked before the resolution + loader chain claimed #32–#39 (N3 #32 … N5 #39), so #32 collided on merge (2026-05-27). The contiguous, pervasively-referenced resolution/loader block kept #32–#39; the single isolated parser slice took the next free number. Global numbers are unique and monotonic, never per-stage-contiguous, so a parser slice sitting at #40 after #29 is expected.

The `when` guard listed for slice 13 in the earlier draft moved to slice 14 (locked 2026-05-22): the production has no caller until match arms exist, so wiring it in slice 13 would land dead code. The relocation does not reorder the cascade — `when` stays adjacent to `MatchArm`, which is where every grammar uses it.

The parser cascade locked 2026-05-21 (`expressions → blocks → statements → patterns → match → catch/defer/return/assert → for`) is now closed. Subsequent parser work continues in the sequenced table below (slices 17–29) before the pipeline moves on to name resolution.

Slice **32** is a later parser follow-up (it took its global number after the name-resolution slices #30/#31): when lambda parameter annotations were locked as **mandatory** (2026-05-27, [../syntax.md#lambda-syntax](../syntax.md#lambda-syntax)), slice 17's bare-`Ident` `LambdaParam` was extended to require `: TypeExpr`, reusing `parse_type_expr` and adding **E0112**. The annotation is what lets the type checker [synthesize a lambda's `Fn` type from its own text](type-system/inference.md) instead of inferring parameter types from the surrounding call.

## Pending — sequenced

All sequenced parser slices have landed. The expression sub-cascade (17–24) and the declaration sub-cascade (25–29) are both closed, and the parser-refinement follow-up — slice 30 (`seed` keyword promotion, global #43) — moved to **Done** above. The pipeline now moves on to name resolution; see [After the parser](#after-the-parser).

Slice 28 (`mod X provides Effect`) landed as a **module-header clause**, not the top-level declaration the prior draft implied. The grammar was specified two incompatible ways across the docs — a braced declaration in `../effects.md` / `../syntax.md` vs. a header line in `../modules.md` — and the conflict was resolved (2026-05-24) in favor of `../modules.md`: the file is the provider, and v1 ships no `mod { ... }` blocks inside files, so a braced declaration form cannot exist. See [03-parser.md · Slice 28](03-parser.md#slice-28-provider-module-header-provides-clause); the `../effects.md` / `../syntax.md` examples were corrected to the header-line form in the same change.

Slice 29 (`actor`) dropped the `uses { Effect <- Provider }` slot and the `<-` token mid-slice (2026-05-24). The earlier draft listed `uses` as a slot, but *per-actor* provider binding is exactly the kind of implementation polymorphism the language discourages: the same effect name resolving to different implementations in different actors. The dependency graph is built callee-driven from each slot's effect rows; when an effect has several implementations, the dev/prod choice between them lives in per-environment infra-as-code config (`config.{env}.ck`), never declared per actor. With no per-actor choice to declare, the binding slot has nothing to bind, so it does not exist. (The `<-` token returns in the config-file grammar — it just does not belong in an actor body.) Custom test mocks are a derived effect (`effect X with Log { test { ... } }`), not a provider binding. See [03-parser.md · Slice 29](03-parser.md#slice-29-actor-declarations).

The `if`/`while`/range row in the prior draft (a single bullet in the wishlist) split into slices 21–23 on sequencing: `if` produces a value, `while` returns `Unit`, and range is an infix operator — three different parser concerns that should land independently. The split does not change scope, only granularity.

`ActorDecl` moved out of blocked (2026-05-22): the actor-lifetime framework locked 2026-05-21 in [../actors.md](../actors.md#actor-lifetime), and the three remaining sub-questions in todo #1 (spawn return type, `Singleton` enforcement, `Bound` parent-coupling) are all **semantic**, not syntactic — they bind during type checking and runtime, not during parsing. The declaration shape (`actor Name { ...slots }`) was decidable, and slice 29 landed it.

## Blocked

Items still gated on an open design decision; no slice number until they unblock.

| Title | Impl doc | Blocked on |
|---|---|---|
| Boolean-keyword algebra (`and` / `or` / `not` / `is` / `is not`) | [03-parser.md · Boolean-keyword algebra](03-parser.md#boolean-keyword-algebra-parens-required) | precedence enumeration in [../syntax.md](../syntax.md); currently emits E0047 |
| HTTP route literals (if language-level) | [03-parser.md · What's blocked](03-parser.md#whats-blocked) | todo #8; design in [../http-routing.md](../http-routing.md) |

## After the parser

Once the parser cascade closes, the next slices move down the pipeline into the docs listed in [README.md · Planned documents](README.md#planned-documents). The numbering continues from wherever the parser left off; each downstream stage opens its own cascade.

| Stage | Impl doc | Status |
|---|---|---|
| Module loader / linker | [module-system/](module-system/README.md) | sliced L1–L5, design locked; **all five slices landed**. The [`FileSystem` abstraction](module-system/README.md#the-filesystem-abstraction) (`ck_load` — trait + `MemFs`), then **L3 + L4** (#33, #34) — `link_project` merges each module's header/impl into one `ModuleScope` (L3, the parked [N1](resolution/N1-hir-symbol-table.md) sub-step) and assembles the project-global `ProjectModuleTable` (L4, E0602 on a duplicate `mod Name`), loader-agnostically as N2 did. **L1 + L2 landed** (#36, #37) — `ck_load::load_project` walks a real directory (`DiskFs`) or a fixture's `MemFs` into the parsed, paired `ModuleFile` set L4 consumes: walk-up root + `project.ck` manifest (`name` + local-path `deps`, recursive closure, **E0604**), `src/`-or-root discovery (excluding `project.ck`/`config*.ck`), `.ckh`/`.ck` pairing, filename↔`mod` check (**E0603**), function-declaring header without impl (**E0404**); a `DiskFs` test loads each `tests/corpus/` app as its own root. **L5 landed** (#38) — `link_project` builds the `ModuleGraph`: a cross-module edge per qualified path head that names another module (the head check shared with N4), a dependency-first resolution order, and cycle detection (**E0601** naming the full `A → B → A` path, golden `tests/resolve/module_cycle.cktest`). Remaining: nested module paths (`Net::Tcp`) and the stdlib unit. The effect table is built separately by N2, not the linker. |
| Name resolution | [resolution/](resolution/README.md) · overview [04-name-resolution.md](04-name-resolution.md) | sliced N1–N8, design locked (N1–N7 landed, N8 spec locked); **N1 landed** (#30) — `ck_hir` substrate + `ck_resolve` collect walk (flat symbol table, E0304 with golden fixtures). **N2 landed** (#31) — project-global `collect_project_effects` pass (`ProjectEffectTable` + E0501), loader-agnostic, with golden fixtures. **N3 landed** (#32) — `resolve_module_bodies` walks every fn body + `const` initializer, assigns a `LocalId` to each binder, resolves value references against the block→module scope stack (lexically-closest-wins, silent nested shadow), and emits E0301 (unresolved reference) + E0305 (same-scope duplicate binder) with golden fixtures. **N4 landed** (#35) — `ck_resolve::paths` resolves value-position qualified paths (`Mod::fn`, `Effect::op`) against the linked module + effect tables, with kind-checking (E0303), structural privacy (E0302), and unresolved-head (E0301); data-variant and type-position paths deferred. **N5 landed** (#39) — `ck_resolve::headers` cross-checks each module's header against its impl inside the linker: a header `fn` signature with no impl body is **E0401**, a header `fn` whose impl signature diverges (structural-shape diff) is **E0403** (goldens `tests/resolve/header_without_impl.cktest`, `signature_mismatch.cktest`, clean companion `header_impl_match.cktest`). The reserved **E0402 was retired** — it has no trigger under purely-structural visibility (an impl-only declaration is simply private, never an error in itself); the caller-side "you referenced a private declaration" error is **E0302**, whose message now names the remedy (declare it in the header). With N5 landed, per-module resolution is complete; the resolver's remaining open walls are type-position paths, data variants, nested module paths (`Net::Tcp`), and the stdlib unit. **N6 landed** (#42) — `ck_resolve::lower_body` projects a resolved body's CST into `ck_hir`'s owned `Expr`/`Stmt`/`Body` tree (the expression HIR [N1](resolution/N1-hir-symbol-table.md) deferred): literals / refs / `let` / blocks / calls, every node carrying its source span (the **projection invariant**), each `Ref` carrying N3's resolution (reused), other forms a spanned `Unsupported`. "The CST is what we wrote; the owned HIR is how it will run" — CST + side-tables stay the editor's view, the tree is the checker's and runtime's view ([N6](resolution/N6-hir-lowering.md)). **N7 landed** (#44) — `ck_resolve` lifts the test surface: top-level `test fn` registers as an ordinary `FnId` carrying a `kind: Test` marker on `FnData` (the only semantic difference from a regular fn — body lowers via the N6 path verbatim); the bundled `test { … }` mock block inside an `effect` declaration resolves uniformly via `ck_resolve::test_blocks`, with the block's `state` fields, `seed fn`s, and op-fn bodies threaded as one flat per-test-block-item frame above each contained body (a bare reference to a sibling state field inside an op body resolves before falling back to the module). Same-block duplicate members fire **E0305**; an actor-only slot (`spawn` / `receive` / `despawn`) inside an effect's test block fires the new **E0307** (`tests/resolve/effect_test_block_with_actor_slot.cktest`, clean companions `test_fn_top_level.cktest` and `effect_test_block.cktest`). The actor-context `test { … }` slot reuses this same lowering when [N8](resolution/N8-actor-decl.md) lands. |
| Type system | [type-system/README.md](type-system/README.md) | sliced TY1–TY8, design locked 2026-05-27; **TY1 landed** (#41) — `ck_types` lands the `Ty` IR, union normalization (`Ty::union`), and the four-case `assignable(from, to)` judgment (identity / tag-membership / `Nothing` / the `String`–`EmptyString` split), unit-tested ([TY1](type-system/TY1-type-ir-and-assignability.md)). It emits no diagnostic — the first `E07xx` fires with TY2's bidirectional checker, which walks the owned HIR ([N6](resolution/N6-hir-lowering.md)) and writes types to a side-table keyed by `ExprId`. The four load-bearing forks (no general subtyping / tagging; trap-on-overflow; closed existentials; local-bidirectional inference) are locked; linear types were dropped. Closure-capture and existential representation defer to the memory model; effect-row checking is the effect-graph stage |
| Effect graph | (`06-effect-graph.md`, not yet scaffolded) | blocked on `Async` (todo #3) and standard effect contracts (todo #7) |
| Runtime / interpreter | [runtime/README.md](runtime/README.md) | scaffolded — built **test-runner-first**; executor slices (R1–R7) gated only on front-end co-evolution, floor slices (R8+) blocked on actor kinds (todo #1) |
| Memory subsystem | [memory-model/README.md](memory-model/README.md) | scaffolded — cross-cutting (M1–M7). Arena core co-lands with the runtime floor (R8); buffers are contract-locked ([type_buffer.md](../stdlib/type_buffer.md)); capabilities/spans/determinism are proposals feeding the ownership-model pass (todo #6, #9) |
| Test runner | [runtime-testing/README.md](runtime-testing/README.md) | scaffolded — the harness side of the [compiler-level-testing](../compiler-level-testing.md) contract (T1–T8). The snapshot harness has shipped; `# tests` evaluation + trap reconciliation (T1) co-lands with R1, mocked-effect tests (T4) with R6, runtime/memory inspection (T5) with R8 + M-slices |

The runtime stage is sequenced **test-runner-first**: its first slice is the smallest engine that executes one `test fn` and emits a `MetaStream` the harness can assert on, and each later slice widens what that runner can execute (pure eval → mocked effects → native leaf → the floor → upcalls). The forced order and the per-slice front-end prerequisites are written out in [runtime/README.md](runtime/README.md). This puts an executing test — and a growing corpus — ahead of the floor machinery rather than behind it.

## How to update this file

When a slice lands, edit this index in the same PR that lands the implementation:

1. Move its row from a pending table to **Done**, with status ✅.
2. If the slice introduces new impl-doc sections, update the **Impl doc** link to point at the most specific anchor (`03-parser.md#slice-N-...`).
3. If a pending slice's design moves to "locked", flip 🚫 → ⬜ and remove the "blocked on" note.

The cascade order itself is locked; do not reorder slices 13–16 without a design-level discussion first.
