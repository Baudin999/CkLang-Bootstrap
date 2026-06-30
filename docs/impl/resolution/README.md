# Name resolution

The `docs/impl/resolution/*` docs describe the **resolver** — the stage that maps every identifier in source to a stable, fully-qualified declaration handle and produces a name-resolved HIR for the type checker. The high-level overview is [`../04-name-resolution.md`](../04-name-resolution.md); this directory is the mechanics, built one slice at a time per [../slices.md](../slices.md). It is the front-end stage that the [runtime](../runtime/README.md) consumes — the executor only ever evaluates what the resolver (and the type checker after it) can already produce typed HIR for.

It runs after parsing (with an AST in hand) and before type-checking. Type synthesis, `where`-predicate checking, and effect-row checking are out of scope here — see [../type-system/](../type-system/README.md) and the planned `06-effect-graph.md` (tracked under [Planned documents](../README.md#planned-documents)).

The output is a HIR where every reference carries a typed handle (`ModuleId`, `TypeId`, `EffectId` + `OpId`, `FnId`, `ConstId`, `FieldId`, `LocalId`). Subsequent passes work in terms of handles, not strings. Original source spans are retained on every reference.

## The two deferred walls

"Full" name resolution stops at two points that no amount of work removes right now. Both are named here so the stage's scope stays honest:

1. **Provider / capability binding — the DI graph.** Parser [slice 29](../slices.md) dropped the per-actor `uses { Effect <- Provider }` binding in favor of a callee-driven model (an actor's effect set is computed from its slots' rows; provider selection is per environment, not per actor). The binding **algorithm is now settled** ([../../effects.md](../../effects.md#resolving-an-effect-to-a-provider)): a row names a concrete provider directly, or names the interface and the build's `… provides Effect` set is searched — one implementation resolves, several need a `config.{env}.ck` `Effect <- Provider` tie-break, zero is an error. The **resolve-side table** has now landed — slice [C2](C2-provider-table.md) builds the project-global `ProviderTable` (`EffectId → providers`, each provider's op-name → impl-`fn` map; diagnostic **E0502** for `provides` naming an unknown effect). What is still deferred to runtime **R6** is the **call-site resolution** that consults it (which provider binds, the config tie-break) and provider signature-coherence checking. The resolver can resolve effect *references* to `EffectId + OpId` and now table the *providers* of each effect — only *which provider binds at a call site* is deferred.
2. **Method-call sugar.** `p.show()` → `Show::show(p)` requires partial type info (see [method-call sugar](#method-call-sugar)), so it interleaves with the type checker. The resolver emits an unresolved-method HIR node; the type checker ([../type-system/](../type-system/README.md), slice TY5) finishes it.

Everything else below is buildable now.

## Status legend

Same as [../slices.md](../slices.md): ✅ landed · ⏳ in progress · ⬜ not started, design locked · 🚫 blocked on an open design item.

## The slice cascade

Slices are local to this stage (`N1…N8`). Global slice numbers (the `slices.md` index) attach at landing, in landing order. N1 (**#30**), N2 (**#31**), N3 (**#32**), N4 (**#35**), and N5 (**#39**) have all landed; the [module loader/linker](../module-system/README.md) interleaves here — N3 landed ahead of its nominal L1–L3 dependency (over the harness module set), then L3 + L4 (**#33**, **#34**) landed loader-agnostically to give N4 the module table it anchors against, the on-disk loader L1–L2 (**#36**, **#37**) and the dependency graph L5 (**#38**) followed, and N5 (the header/impl cross-check, run inside the linker) closed per-module resolution. **N6** (**#42**) then lowered each resolved body's CST into the owned expression HIR — the realization of the expression HIR [N1](N1-hir-symbol-table.md) deferred. **N7** (**#44**) lifts the test surface — top-level `test fn` (registered as a `FnId` with `FnKind::Test` so the test runner can filter it) and the bundled `test { … }` block inside an effect (`state` fields, `seed fn`s, op bodies share one flat test-block-item scope threaded above the module) — closing the body-resolution gap N1/N2 left for effect-internal test blocks and adding **E0307** for actor-only slots inside an effect's test block. **N8** (**#45**) lifts `ActorDecl` and reuses N7's test-block lowering for the actor's `test { … }` slot — registering the actor in the module symbol table via `ItemRef::Actor`, building the per-actor item scope (state fields + root consts + helper fns), lowering every slot body through N6's path, and firing the new **E0306** on a duplicate single-kind slot (`spawn` / `despawn`). With N8 landed, every body-bearing surface visible at slice 29 of the parser resolves.

| # | Slice | What it lands | Gating fixture — the diagnostic that fires | Global # | Status |
|---|---|---|---|---|---|
| [**N1**](N1-hir-symbol-table.md) | HIR + handle interner + symbol table | HIR node shape; the handle interner (`ModuleId`/`TypeId`/`TraitId`/`FnId`/`ConstId`/`FieldId`/`EffectId`+`OpId`/`LocalId`); per-module symbol table built before any body resolves (enables unrestricted intra-module forward refs) | a record/data/fn/const module builds a complete symbol table; a duplicate top-level name is rejected | #30 | ✅ |
| [**N2**](N2-effect-uniqueness.md) | Effect-uniqueness pass | the front-loaded, project-global pass: collect every `effect Name` in the dependency closure into a `ProjectEffectTable`; pure duplicate detection, independent of provider binding | a duplicate `effect Name` across the closure fires **E0501** naming both locations | #31 | ✅ |
| [**N3**](N3-local-scope-resolution.md) | Local & item scope resolution | `let` / params / pattern / match-arm / lambda / `for` / `catch` binders → `LocalId`; the block scope level; body references resolve against block→module | a reference resolves to the right binder; an unknown identifier is diagnosed (**E0301**); a same-scope duplicate binder is diagnosed (**E0305**); a nested shadow resolves lexically-closest-wins, silently | #32 | ✅ |
| [**N4**](N4-qualified-paths.md) | Module & cross-module paths | value-position `Foo::bar` / `Effect::op` segment narrowing, kind-checking (type vs value position), private-from-outside; anchored on the linked module table ([L3–L4](../module-system/README.md)) | wrong-kind → **E0303**; private access → **E0302**; unresolved head → **E0301** | #35 | ✅ |
| [**N5**](N5-header-impl-matching.md) | Header/impl matching | cross-check each module's `Name.ckh` against `Name.ck` (run in the linker); `fn` signature ↔ body pairing | missing impl body → **E0401**; signature mismatch → **E0403** (E0402 retired — see [N5](N5-header-impl-matching.md#why-there-is-no-e0402)) | #39 | ✅ |
| [**N6**](N6-hir-lowering.md) | Body lowering → owned HIR | project a resolved body's CST into `ck_hir`'s owned `Expr`/`Stmt`/`Body` tree (`ck_resolve::lower`): literals / refs / `let` / blocks / calls, with each `Ref` carrying the resolution N3 computed and every other form a spanned `Unsupported` placeholder; the projection invariant (every node carries its source span) | no diagnostic — gate is structural: a body round-trips to an owned tree, every node carries a source span, and a `Ref` carries N3's resolution | #42 | ✅ |
| [**N7**](N7-test-decl.md) | Test declarations + bundled test block | top-level `test fn Name(…)` registered as a module-level `FnId` with `kind: Test`, body lowered via N6; the bundled `test { … }` block (`state` fields, `seed fn`s, op bodies) lowered uniformly whether inside an `effect` or an `actor`; per-test-block item scope threaded above the enclosing decl; **E0307** rejects actor-only slots inside an effect's test block | a `test fn`'s body resolves with its effect-typed parameter; an `effect Foo { test { … } }` block's `state` and op bodies resolve via the per-test-block item scope; an `effect Foo { test { spawn() {} } }` fires **E0307** | #44 | ✅ |
| [**N8**](N8-actor-decl.md) | Actor decl + per-actor item scope | `ActorId` handle; `actor Name { … }` registered in the per-module symbol table; per-actor item scope (`state` fields, root `const`s, helper `fn`s) threaded as scope level 2; each slot body (`spawn` / `despawn` / `http` / `receive<T>` / actor-root `const`) lowered to an owned `Body` via N6's path; the `test { … }` slot reuses N7's test-block lowering with the actor item scope threaded above | a state field referenced inside `spawn` resolves via the per-actor item scope; two `spawn` slots in one actor fire **E0306** | #45 | ✅ |

Each row's `#` links to that slice's **refinable spec file** (`N1-*.md` … `N5-*.md`): its goal, gating fixture, what it produces, dependency, and open questions, grown before and as the slice lands. This table stays the index.

N1's gating fixture is met — `collect_module` builds the flat per-module symbol table and rejects duplicates with [E0304](../08-diagnostics.md#registry). The once-deferred sub-step, the **header/impl merge** (a `.ckh` public declaration sharing one symbol with its `.ck` body via `ModuleScope::lookup_mut`), has since landed in the linker ([L3](../module-system/README.md)): `collect_file_decls` folds a header file (public) and its impl file into one scope, flipping `has_impl` on the merged symbol. See [N1 · the per-module symbol table](N1-hir-symbol-table.md#the-per-module-symbol-table).

N2's gating fixture is met — `collect_project_effects` builds the `ProjectEffectTable` over the supplied module set and emits [E0501](../08-diagnostics.md#registry) on a recurring effect name. The pass is loader-agnostic (it needs the module *set*, not a dependency *order*), so it landed ahead of the [module loader](../module-system/README.md); see [N2 · Landed](N2-effect-uniqueness.md#landed).

N3's gating fixture is met — `resolve_module_bodies` walks every function body and `const` initializer, assigns a `LocalId` to each binder, and resolves every value-position reference against the scope-frame stack: a body-local binder (inner→outer, lexically-closest-wins), else a module-level declaration, else [E0301](../08-diagnostics.md#registry). A same-scope duplicate binder is [E0305](../08-diagnostics.md#registry); a nested-scope shadow is legal and silent. Like N2, N3 landed **ahead of the module loader**: its block-scope mechanics resolve against the single-module symbol table N1 already produces, and the loader's merged `.ckh`/`.ck` scope later enriches the *module-scope fallback level* without changing them. The CST-shape knowledge N3 needs lives entirely in the `ck_syntax` body projection (`bodies.rs`), since `ck_resolve` does not depend on `ck_lex` and so cannot match a `SyntaxKind`. See [N3 · the shadowing rule](N3-local-scope-resolution.md#the-shadowing-rule).

N4's gating fixture is met — `ck_resolve::paths::resolve_qualified` resolves a value-position qualified path against the linked module table ([L4](../module-system/README.md)) and the effect table: it anchors the head to a module or effect, narrows each `::` segment, kind-checks the final segment ([E0303](../08-diagnostics.md#registry)), and enforces structural privacy ([E0302](../08-diagnostics.md#registry)); an unresolved head or segment is [E0301](../08-diagnostics.md#registry). It is fed by the linker ([L3 + L4](../module-system/README.md)), which landed loader-agnostically over the harness module set (as N2 did) to build the `ProjectModuleTable` and emit [E0602](../08-diagnostics.md#registry) on a duplicate `mod Name`. Data-variant paths (`Color::Red`) and type-position paths stay deferred — see [N4 · two deferred boundaries](N4-qualified-paths.md#two-deferred-boundaries-point-and-stop). The **on-disk loader (L1–L2)** has since landed (`ck_load`: walk-up root + `project.ck` manifest, `src/`-or-root discovery, `.ckh`/`.ck` pairing, **E0603**/**E0404**/**E0604**), feeding the same linker over a real directory or a fixture's `MemFs` ([module-system](../module-system/README.md)). The dependency graph + cycles (L5, **E0601**) and the header/impl cross-check (N5, **E0401**/**E0403**) have since landed, closing per-module resolution; the remaining open walls are type-position paths, data variants, nested module paths, and the stdlib unit.

N6's gate is met — `ck_resolve::lower_body` projects a resolved body (a `fn` body block or a `const` initializer) into [`ck_hir`](../../../src/rust/crates/ck_hir/src/lib.rs)'s owned `Body`: literals, references, `let`, blocks, and calls become owned `Expr`/`Stmt` nodes, each carrying its source span (the **projection invariant**), with every `Ref` carrying the [`Resolution`](N3-local-scope-resolution.md) N3 computed (reused, not recomputed — looked up by head-name span). Any surface form outside this frame lowers to a spanned `Unsupported` placeholder a later slice replaces, so the tree stays total. This realizes the expression HIR [N1](N1-hir-symbol-table.md) deferred: "the CST is what we wrote; the owned HIR is how it will run." The CST + N3's span-keyed side-tables remain the editor's source-faithful view; this owned tree is the type checker's and runtime's lowered view. The type checker (TY2) walks it and writes types to a side-table keyed by `ExprId`, leaving the tree immutable. See [N6 · the projection](N6-hir-lowering.md).

N7's gate is met — `ck_resolve` lifts the test surface across the two contexts it appears in today. A top-level `test fn Name(…)` projects through `DeclHead::Test` and allocates as an ordinary `FnId` with `FnData::kind = FnKind::Test` (the only semantic difference from a regular fn at this stage; the body lowers via the N6 path verbatim, and the marker is what the test runner reads to filter). The bundled `test { … }` mock block inside an effect is resolved by `ck_resolve::test_blocks::resolve_effect_test_block`: it collects every member name (state fields, `seed fn`s, op fns) into one flat per-test-block scope (emitting **E0305** on any same-block duplicate), rejects any actor-only slot (`spawn` / `receive` / `despawn`) the parser superset-accepted with **E0307** (primary on the offending keyword, secondary label on the enclosing `effect`), and resolves each body inside the block with the test-block items threaded as one extra outer frame above the body's parameters — so a bare reference inside an op body resolves to a sibling state field / seed fn / op fn before falling back to the module's symbol table. The CST shape and the same `BodyResolver` frame mechanism are reused; only the new outer-bindings entry point (`BodyResolver::push_outer_bindings`) is added. Goldens: `tests/resolve/test_fn_top_level.cktest` (top-level `test fn`), `tests/resolve/effect_test_block.cktest` (clean effect-context block — state fields, seed fn, op body), `tests/resolve/effect_test_block_with_actor_slot.cktest` (E0307 fires on `spawn` inside an effect's block). The actor-context `test { … }` slot reuses this same lowering when [N8](N8-actor-decl.md) lands.

## What's locked

The rules below come from already-locked language design. The resolver implements them; it does not re-decide them.

- **Module path = directory structure + `mod Name` header.** Filename must match. [../../modules.md](../../modules.md).
- **Two-file model per regular module** (`Name.ckh` for the public API + `Name.ck` for bodies + privates).
- **Visibility is purely structural**: declarations in the header are public; impl-only declarations are private. No `pub` keyword anywhere.
- **Header declarations may only reference other header declarations or stdlib/primitive types.**
- **Effects, actors, traits, and provider modules are self-specifying** — no separate header file; their full surface is part of the impl.
- **No `use` imports.** Every cross-module reference is fully qualified.
- **Project-global effect-name uniqueness.** Duplicate `effect Name` declarations across the dependency closure are E0501 ([../../effects.md](../../effects.md), project-cklang memory).
- **PascalCase for type-level declarations** (`data`, `record`, `trait`, `effect`, `actor`, `mod`, provider modules). Effect operation names are lowercase. Value-level identifier casing is open.
- **The four-symbol grammar removes context-dependent disambiguation.** `Foo::bar` is a type/module path; `foo.bar` is a value member access. The resolver knows which kind of thing it is reaching from the syntax alone ([../../syntax.md#the-orthogonal-four-symbol-rule](../../syntax.md#the-orthogonal-four-symbol-rule)).
- **Flat top-level namespace** (locked 2026-05-26). One namespace per module — no separate type vs. value space. Any name declared twice, regardless of kind, is a duplicate (**E0304**); the same text may not be both a type and a value. `data` variants are qualified members (`Type::Variant`), not bare top-level names, so they never compete in it. See [N1](N1-hir-symbol-table.md#the-per-module-symbol-table).

## What's open

These gate parts of the resolver:

- **Capability / provider-binding algorithm** — the DI graph. Open ([../../effects.md](../../effects.md), project-cklang memory). See [the two deferred walls](#the-two-deferred-walls); needed at runtime R6, not before.
- **`const` evaluation rules** ([open-questions.md item #25](../../open-questions.md#25-const-evaluation-rules)). Gates compile-time evaluation of constants used in type positions. (The previous `comptime` framing — open-questions item #1 — was dropped 2026-05-22; this is its surviving piece.)
- **Stdlib scope contents.** Depends on what the stdlib actually contains; gated on todo #7 (standard effect contracts).
- **Cross-module visibility of `data` and `record`** beyond direct dependents (Rust-style graph-proximity privacy vs. flat public namespace). Open.

Mechanics below describe what the resolver does *around* these. Where a specific algorithm depends on one of them, the doc points and stops.

## The effect-uniqueness pass

Runs once per build, before any per-module resolution. Covers the local project plus all transitive dependencies' effect declarations. This is slice [N2](N2-effect-uniqueness.md).

### Algorithm

1. Walk every module's AST in the dependency closure (project + libs).
2. Collect every `effect Name { ... }` declaration into a `HashMap<EffectName, SourceLoc>`.
3. On insertion collision, emit **E0501** ("effect `Name` declared in two places") naming both source locations. Both registrations are kept marked-conflicting so downstream stages do not cascade further errors on the same name.
4. The pass output is a `ProjectEffectTable` mapping `EffectName -> EffectId`, with each `EffectId` pointing at its operation surface (op names + parsed signatures).

### Why front-loaded

Per [../../effects.md](../../effects.md) and project-cklang memory: supply-chain security. A malicious dependency shipping `effect Log` must be detected before any code references `Log::info` — the operations look identical at call sites, only the conflict is the signal. Running this pass first means the error surfaces before any cascade of "unknown symbol" diagnostics that would bury it.

## Per-module resolution

Each module is resolved independently after the effect-uniqueness pass. Module order is by dependency topology — a module's header is resolved before any dependent module's references to it are checked.

### Scope stack

For an identifier reference inside a module, lookup walks inner-to-outer:

| # | Scope | Contains |
|---|---|---|
| 1 | **Block** | Local bindings: `let`, pattern bindings, `match`-arm bindings, lambda parameters, function parameters, `for` bindings. |
| 2 | **Item** | The enclosing declaration's binders: trait type parameters (ordinary generics — see [../../traits.md](../../traits.md)), actor `state` fields, actor `const`s, `impl` `self`. |
| 3 | **Module** | Declarations in this module's header (public) and impl (private). Includes the implicit self-reference `mod ThisModule`. |
| 4 | **Project effects** | The `ProjectEffectTable` built by the effect-uniqueness pass. |
| 5 | **Stdlib** | Names from the standard library. Always visible without import. |
| 6 | **Primitives** | `Int`, `String`, `EmptyString`, `Bool`, `Nothing`, `List`, `Map`, etc. Always visible. |

Shadowing of stdlib or primitives is a compile error. The rest of the rule is **locked** (2026-05-27, slice [N3](N3-local-scope-resolution.md#the-shadowing-rule)): a same-scope duplicate binder is an error (**E03xx**), but an inner scope may shadow an enclosing block / item / module binder — lexically-closest-wins, with **no** compiler diagnostic. Discouraging that legal shadow is a style-lint concern, not a compiler one.

### Cross-module references

Every cross-module reference is fully qualified: `Net::Tcp::Socket`, `Parser::split::<Int>`, `OrderTelemetry::checkout_completed`. Resolution (slice [N4](N4-qualified-paths.md), landed for value position):

1. Split the path at `::` (`PathExpr::segments()`).
2. The first segment must be a visible top-level module *or* a project effect. If neither, **E0301** (the qualified-path half of the code). A same-module **type** head is a `data`-variant access, deferred (see [N4 · deferred boundaries](N4-qualified-paths.md#two-deferred-boundaries-point-and-stop)).
3. Each subsequent segment narrows the current node: item in module → operation of effect. (`data` variant and nested-module narrowing are deferred.)
4. The final segment's *kind* must fit the grammar position. A value position expects a value-like (`fn` / `const` / effect op); a type or module there is **E0303 wrong-kind reference**. (The type-position side awaits the type-annotation walk.)
5. Resolving to a private (impl-only) declaration from *outside* its module is **E0302 name not in header**.

These codes live in the `E03xx` (resolution), `E04xx` (header/impl), and `E06xx` (modules) blocks of the locked [stage-block scheme](../08-diagnostics.md#the-code-block-scheme); the registry in [08-diagnostics.md](../08-diagnostics.md#registry) is the source of truth — E0301/E0302/E0303 are registered (N4) and E0602 (L4); each carries a golden fixture.

### Header/impl matching

After a module's `Name.ckh` and `Name.ck` are linked into one merged scope, the resolver cross-checks them (slice [N5](N5-header-impl-matching.md), `ck_resolve::headers`, run inside the linker). Only **functions** are split across the two files (signature in the header, body in the impl); a `record` / `data` / `const` lives wholly in one file ([modules.md](../../modules.md#what-goes-where)), so the check is over `fn` declarations:

- Every header `fn` signature must have a matching impl body → **E0401 header without impl** if missing.
- A header `fn` and its impl body must declare the same signature shape → **E0403 header/impl signature mismatch** (a self-contained diff carrying both shapes).

There is **no E0402.** Under purely-structural visibility an impl-only declaration is simply private, never an error in itself ([modules.md enforcement rule 2](../../modules.md#compiler-enforcement)); the reserved producer-side code was retired. The companion consumer-side error — *referencing* a private declaration from another module — is **E0302** (above, N4), whose message names the remedy: declare it in the header to make it public. See [N5 · why there is no E0402](N5-header-impl-matching.md#why-there-is-no-e0402).

### Forward references

Forward references **within a module** are unrestricted: a function may reference a record declared later in the same file. The resolver builds a complete symbol table for the module's header and impl before resolving any reference body — this is the symbol-table half of slice [N1](N1-hir-symbol-table.md).

Forward references **across modules** are restricted to the dependency DAG. Module cycles are detected upstream, when the [linker](../module-system/README.md) builds the dependency graph — **E0601** ([loader L5](../module-system/README.md)) names the full cycle — so N4 resolves paths against an already-acyclic graph.

### Method-call sugar

`p.show()` desugars to `Show::show(p)` when uniquely resolvable ([../../traits.md](../../traits.md) via project-cklang memory). This is one of [the two deferred walls](#the-two-deferred-walls) — it needs partial type info, so the resolver emits an unresolved-method node and the type checker finishes it:

1. Look up the type of `p` (requires partial type info; method-call sugar resolution interleaves with type inference — see [../type-system/inference.md](../type-system/inference.md)).
2. Find all traits `T` such that `impl T on TypeOf(p)` is in scope and `T` declares an `fn show`.
3. If exactly one match: rewrite to `T::show(p)`.
4. If zero: **E050X method not found**.
5. If multiple: **E050Y ambiguous method** naming all candidates.

## HIR after resolution

The resolved HIR replaces every identifier reference in the AST with a typed handle. Each handle is:

| Handle | What it points to |
|---|---|
| `ModuleId` | A module declared somewhere in the project. |
| `TypeId` | A `record`, `data`, or `data` variant. |
| `TraitId` | A trait declaration. |
| `EffectId` + `OpId` | An effect and one of its operations. |
| `FnId` | A function declared in a module, actor, trait, or `impl`. |
| `ConstId` | A `const` declaration. |
| `FieldId` | A record or actor `state` field. |
| `LocalId` | A block-scoped binding (let, parameter, pattern binding). |

Every handle resolves through a stable interner; equal handles compare equal in O(1). Source spans are retained on every reference for diagnostics. The HIR node shape and the interner land in slice [N1](N1-hir-symbol-table.md).

## Open questions

- ~~Shadowing rules at scope boundaries~~ — **resolved 2026-05-27** ([N3 · the shadowing rule](N3-local-scope-resolution.md#the-shadowing-rule)): same-scope duplicate → error; inner-scope shadow of an enclosing binder → allowed, silent at the compiler. A separate **style-lint layer** (its severity model an [open thread](N3-local-scope-resolution.md#why-nested-shadowing-is-silent-at-the-compiler), to reconcile with the locked no-warnings principle) is where a shadow would be flagged.
- Capability / provider-binding algorithm — blocked on a dedicated design conversation; see [the two deferred walls](#the-two-deferred-walls).
- Stdlib scope contents — gated on todo #7.
- Cross-module visibility of `data` / `record` (graph-proximity vs flat) — open; surfaces in [N4](N4-qualified-paths.md).
- Whether a single module may declare multiple actors with overlapping `http` paths (compile-time route-collision check). Probably yes-detect / no-allow once route templating lands (todo #8).

## How this integrates with `slices.md`

This directory is the detail doc for the **name-resolution** stage of [../slices.md](../slices.md) — the role [03-parser.md](../03-parser.md) plays for the parser and [runtime/README.md](../runtime/README.md) plays for the executor. When a resolution slice lands: assign its global number in `slices.md` (in landing order — N1 took #30, N2 #31), move its row to **Done** there, and point the row at the most specific anchor here or at the slice's `Nn-*.md` file. The `N1…N5` labels are this doc's internal sequence; they are not global slice numbers.
