# N1 — HIR + handle interner + symbol table

| | |
|---|---|
| **Phase** | Foundation |
| **Status** | ✅ landed — substrate in `ck_hir`, the `ck_resolve` collect walk (via a `ck_syntax` declaration-head projection), and E0304 with golden fixtures. Header/impl merge deferred to the two-file loader (see [Landed](#the-per-module-symbol-table)) |
| **Depends on** | — (first resolution slice) |
| **Produces** | HIR node shape; the handle interner; the per-module symbol table |
| **Parser prerequisite** | top-level declarations — `record`/`data`/`fn`/`trait`/`impl`/`const`/`effect`/`test`/provider/`actor` (slices 5–9, 25–29, all landed) |
| **Global slice #** | #30 (landed) |

The foundation of the [name-resolution cascade](README.md#the-slice-cascade): the data substrate every later slice resolves *into*. Deliberately lands no body resolution — just the HIR shape, the interner, and the symbol table that makes intra-module forward references work.

## Goal

1. Define the **HIR** as a typed tree paralleling the AST, with identifier references replaced by typed handles (see [HIR after resolution](README.md#hir-after-resolution)).
2. Land the **handle interner** for every handle kind (`ModuleId`/`TypeId`/`TraitId`/`FnId`/`ConstId`/`FieldId`/`EffectId`+`OpId`/`LocalId`); equal handles compare equal in O(1).
3. Build the **per-module symbol table** by collecting every top-level declaration in the header and impl *before* resolving any body — this is what makes [forward references within a module](README.md#forward-references) unrestricted.

## Gating fixture

A module with `record` / `data` / `fn` / `const` declarations builds a complete, queryable symbol table; a duplicate top-level declaration name is rejected with **E0304** (duplicate top-level declaration), the first code registered under the [stage-block scheme](../08-diagnostics.md#the-code-block-scheme) in the resolution block (`E03xx`).

## Scope

- **In:** HIR node types; the interner for all handle kinds; symbol-table construction over header + impl; duplicate-top-level-name detection.
- **Out:** body / reference resolution (N3+); the effect-uniqueness pass (N2); cross-module paths (N4).

## Design

### Decision: HIR is a fresh owned tree, not a CST overlay

This resolves the slice's central open question. The HIR is **new owned data in `ck_hir`** — a typed tree the resolver *builds* from the syntax tree — not a side-table of annotations keyed back onto syntax nodes.

The alternative (the rust-analyzer-style overlay: keep the syntax tree as the spine, attach resolution facts in `HashMap<AstId, _>` side-tables) was rejected for v0 on four grounds, each grounded in the codebase as it stands today:

1. **No node-id infrastructure exists.** `ck_syntax` is CST-only (`SyntaxNode` = `kind` + `span` + `children`); there is no typed AST and no stable per-node id. An overlay's first requirement is a stable key into the tree (r-a's `AstPtr` / `SyntaxNodePtr`). A fresh tree needs none of that — it carries its own identity in its own handles. Building node-id machinery just to avoid copying a small tree is a poor trade at this stage.
2. **The HIR changes shape — it is not a 1:1 annotation of syntax.** Resolution and desugaring rewrite the tree: method-call sugar `p.show()` → `Show::show(p)` ([deferred wall #2](README.md#the-two-deferred-walls)), and later lowerings (`for`/`while`/lambda capture) produce HIR nodes with **no single CST counterpart**. An overlay keyed on syntax ids has nowhere to hang a node that corresponds to no syntax node; you end up with the source-map bookkeeping r-a needs precisely because it overlays. A fresh tree just builds the lowered node and stamps it with the span of the construct it came from.
3. **v0's consumer is a tree-walker, not a query engine.** `ck_eval` walks the HIR (the [runtime stage](../runtime/README.md), executor core [R1](../runtime/R1-executor-core.md)); it wants self-contained, owned input it can recurse over, not a structure that holds borrows back into the CST.
4. **Incrementality is explicitly deferred.** The overlay's one decisive advantage is cheap re-keying under edits — but [N1's interner backing is plain now, salsa-wrapped in `ck_db` later](README.md), and salsa memoizes the *HIR-producing query* perfectly well without an overlay. Even rust-analyzer lowers function bodies to an **owned** HIR tree with a `BodySourceMap` on the side; we adopt that owned-tree half and use `Span` as the source link, deferring r-a's `AstPtr` source-map machinery until the editor needs node-precise back-mapping (rename/refactor), which v0 does not have.

**Consequences that bind later slices:**

- The CST stays the lossless source of truth for the formatter and editor ([03-parser.md](../03-parser.md)); the HIR is a *downstream artifact*, never a mutation of the CST.
- The source link from HIR back to source is the `Span` every node carries (below) — not a syntax-node pointer. A richer source-map can be added beside the HIR if and when the editor needs node-precise mapping; it is not N1, and the fresh-tree choice does not preclude it.
- The type checker refines HIR into typed HIR (THIR) as its own owned tree or in-place pass — it never has to reach back through a syntax overlay to do so.

### What lands where

Boundaries follow [01-front-end.md](../01-front-end.md#workspace-layout):

| Crate | N1 deliverable |
|---|---|
| `ck_hir` | HIR node types; the handle newtypes; the interner (string table + per-kind handle arenas). The canonical owner of resolved data. |
| `ck_resolve` | The *logic*: the minimal AST walk that collects declarations and drives the interner to build the symbol table. No HIR types of its own. |
| `ck_syntax` | A **minimal typed AST projection** over the CST — only the accessors N1 needs (top-level declaration heads + their names). Grows per later slice; N1 does not build the whole AST. |

Putting the interner in `ck_hir` (not `ck_resolve`) keeps it the single owner of HIR identity, so the type checker and eval depend only on `ck_hir`, never on resolver internals. When `ck_db` lands it wraps this interner as a query input; nothing in `ck_hir`'s public shape needs to change. *(Soft call — flagged in open questions; the string interner could later promote to a shared `ck_intern` crate if `ck_lex`/`ck_diag` come to need interned names too.)*

### The typed AST projection (prerequisite, grown minimally)

`01-front-end.md`'s pipeline names an "AST projection (typed view over the CST)" step that does not exist yet — the parser emits a raw `SyntaxNode`. Rather than hand-match `SyntaxKind` + child indices inside the resolver (which would scatter CST-shape knowledge and break on every grammar tweak), N1 introduces typed accessors in `ck_syntax` for **exactly the declaration heads it walks** — e.g. `FnDecl::name()`, `RecordDecl::name()`, `ConstDecl::name()`. Bodies and expressions get projected later, when N3 needs them. This keeps N1 a genuine smallest-vertical and makes the AST projection grow demand-driven rather than as one big up-front layer.

### The interner: two mechanisms behind one word

The README says "every handle resolves through a stable interner; equal handles compare equal in O(1)." That covers two mechanically different things; N1 implements both and keeps them distinct:

- **String interning (dedup).** Identifier text is interned once into a `Symbol` (a `u32` newtype). Equal names share one `Symbol`, so every name comparison during resolution is a `u32` compare, not a `str` compare. This is the workhorse the symbol table is keyed on.
- **Handle allocation (arena, not dedup).** Each *declaration* gets a dense `u32` id from a per-kind arena. These are not dedup-interned — every declaration is unique by construction — but they are stable and O(1)-comparable, which is all the README requires.

| Handle | Allocation | Points to |
|---|---|---|
| `ModuleId` | arena | a module in the project |
| `TypeId` | arena | a `record`, `data`, or `data` variant |
| `TraitId` | arena | a trait declaration |
| `FnId` | arena | a function (module / actor / trait / impl) |
| `ConstId` | arena | a `const` |
| `FieldId` | arena | a record or actor `state` field |
| `EffectId` | arena | an effect declaration |
| `OpId` | arena | one operation; the op record carries its parent `EffectId` |
| `Symbol` | interned (dedup) | a piece of identifier text |
| `LocalId` | **body-scoped** counter | a block binding — see below |

A `data`, a `record`, and each `data` variant all map to a `TypeId` because `data` is sugar over records + an `or`-union ([types.md](../../types.md#data-is-sugar-over-records--or-unions)): every variant is itself a record (a type), and the group name is the union of them. The collect walk records them as types on that basis; the parser surface (`data … { … }`) is unchanged — the expansion is a lowering step, not a parse-time rewrite.

`LocalId` is the one handle that is **not** project-global: it is unique only within its owning body (an `FnId`, an actor handler, a lambda). Two functions both have a `LocalId(0)`; they are disambiguated by their owning body, never compared across bodies. N1 lands the type and the per-body allocation discipline; locals are *populated* in N3. Module-level handles, by contrast, are global to the interner.

`OpId` is allocated globally (one arena) with a back-pointer to its `EffectId`, mirroring the other handles, rather than scoped within its effect — chosen for uniformity of equality; flagged as a minor open item.

### The per-module symbol table

Built in two phases per module, before any body resolves — this two-phase structure is what makes intra-module forward references unrestricted ([forward references](README.md#forward-references)):

1. **Collect.** Walk the module's top-level declarations (both files — see below) and register each name → handle, with its kind and visibility.
2. *(later slices)* Resolve bodies and references against the now-complete table.

**Flat namespace** (locked 2026-05-26). Top-level names live in a **single** namespace per module — there is no separate type vs. value space. Any name declared twice, *regardless of kind*, is a duplicate; the same text may not be both a type and a value. This is the simplest rule and gives the cleanest error, and it matches the language's "the four-symbol grammar removes context-dependent disambiguation" rule ([syntax.md](../../syntax.md#the-orthogonal-four-symbol-rule)) — a flat namespace removes the "is this the type or the value `Foo`?" question entirely. Nothing in the language needs the same text to be both: records construct via literals (not an eponymous function), and `data` variants are qualified members (`Type::Variant`), never bare top-level names ([types.md](../../types.md)).

**Header + impl merge.** Only regular `mod` modules have the two-file split (`Name.ckh` public API + `Name.ck` bodies/privates); effects, actors, traits, and provider modules are self-specifying and single-file ([README · what's locked](README.md#whats-locked)). For a two-file module, a header declaration and its impl counterpart are **one symbol** (public, has-impl), not a duplicate — the resolver merges them by name (via `lookup_mut`, flipping `has_impl`), rather than re-inserting. Verifying that the header and impl *signatures agree* is N5's job.

**Duplicate detection** (the gating fixture) fires when `insert` finds the name already bound — the same name declared twice within one file, never on a legitimate header/impl pair. On collision the resolver emits **E0304** naming both locations and keeps the registration marked-conflicting, so downstream slices don't cascade "unknown symbol" errors on the same name (mirroring the [effect-uniqueness pass](README.md#the-effect-uniqueness-pass)).

*Smallest-vertical note:* the first landing can target a single-file module (collect + duplicate-detect) and add the header/impl merge as the immediately following step within N1. Splitting it out is a sequencing call for landing time, not a design change.

**Landed.** Two commits:

1. *Substrate* — id newtypes, the `Interner` (string dedup + module/type/fn/const arenas), and the flat `ModuleScope` with `insert`/`lookup`/`lookup_mut` and the `Conflict` return — in `ck_hir` (`src/rust/crates/ck_hir/src/lib.rs`) with unit tests.
2. *Collect walk* — `ck_syntax::ast` projects the declaration heads (`DeclHead` + `RecordDecl`/`DataDecl`/`FnDecl`/`ConstDecl`/`ModuleHeader`, name = first direct `Ident` token); `ck_resolve::collect_module` walks a `SourceFile`, interns names, allocates handles, and builds the `ModuleScope`, emitting **E0304** (a primary span on the duplicate plus a "first declared here" label on the original — a minimal secondary-label form added to `ck_diag`). Wired into `ck_cktest::render`, with golden fixtures `tests/resolve/symbol_table.cktest` (clean four-kind module) and `tests/resolve/duplicate_decl.cktest` (the error).

**Remaining N1 step.** The header/impl merge (`lookup_mut` flipping `has_impl` for a `.ckh`/`.ck` pair) is unreachable until a two-file module loader exists; the collect walk treats each file as single-file and records declarations as impl-side (`has_impl`, private). The merge follows the loader.

## Blocked on

Nothing. The interner *backing* — a plain interner now vs. a salsa-style query in `ck_db` later — is a build decision deferred to `ck_db`; N1 ships a plain interner and the query layer wraps it when `ck_db` is built.

## Open questions / to refine

- ~~Whether HIR is a fresh tree or an overlay keyed on AST node ids.~~ **Decided: fresh owned tree** ([above](#decision-hir-is-a-fresh-owned-tree-not-a-cst-overlay)). Span is the source link; an `AstPtr`-style source-map is deferred until the editor needs node-precise back-mapping.
- ~~Diagnostic-code scheme — dense sequence vs. stage-block.~~ **Decided: stage-block** ([08-diagnostics.md](../08-diagnostics.md#the-code-block-scheme), locked 2026-05-26). Existing codes (`E0001`–`E0115`) are grandfathered into the syntax block with zero renumbering; resolution owns `E03xx`; N1's duplicate-name code is **E0304**.
- ~~AST-projection scope — full layer vs. demand-driven.~~ **Decided: demand-driven** — `ck_syntax`'s typed projection grows declaration-heads-first; bodies/expressions project when N3 needs them.
- `OpId` global vs. effect-scoped — recommended global with an `EffectId` back-pointer; minor.
- Where the string interner lives long-term — `ck_hir` now; possible promotion to a shared `ck_intern` crate if `ck_lex`/`ck_diag` need interned names.
- ~~Same-scope shadowing is not decided here~~ — **decided in [N3](N3-local-scope-resolution.md#the-shadowing-rule)** (locked 2026-05-27): same-scope duplicate → error; inner-scope shadow → allowed and silent at the compiler.
