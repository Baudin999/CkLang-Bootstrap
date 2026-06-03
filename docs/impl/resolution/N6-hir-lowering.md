# N6 — Body lowering → owned HIR

**Status:** landed (global slice **#42**). Owned HIR in [`ck_hir`](../../../src/rust/crates/ck_hir/src/lib.rs); the lowering pass in [`ck_resolve::lower`](../../../src/rust/crates/ck_resolve/src/lower/mod.rs).

N6 realizes the expression-level HIR that [N1](N1-hir-symbol-table.md) named but deferred. It is the boundary between the two views of a program:

> **The CST is "what we wrote"; the owned HIR is "how it will run."** A language is the mapping between them.

The CST (`ck_syntax`) plus the resolver's span-keyed side-tables stay the **source-faithful** view the editor reads (highlighting, go-to-def, resilient error recovery). The owned HIR is the **lowered** view the type checker and runtime consume. The two are not in competition — they serve different consumers. (Reasoning: "what would Erlang do" — the BEAM pipeline lowers aggressively into owned IRs; even Dialyzer types the lowered form, not source.)

## The projection invariant

Every HIR node carries its source [`Span`](../../../src/rust/crates/ck_span/src/lib.rs). A node synthesized by a later desugaring pass (`data`-lowering, method-sugar `p.show()` → `Show::show(p)`, `with`-projection) inherits the span of the surface construct it lowers from. So a type error, a runtime panic, or a failed assert **always blames the exact source we wrote** — never desugared internals. This is the [errors-at-the-core](../../errors.md) principle at the IR level: never lose "where in the language we made a booboo."

## What landed

The owned tree (`ck_hir`):

- **`Body`** — a flat arena of `Expr` nodes indexed by `ExprId`, plus a `root`. Per-expression analysis results (types, in [`ck_types`](../type-system/README.md)) live in **side-tables keyed by `ExprId`**, so the tree is **immutable after lowering** and the checker is a clean separate pass. (Resolution is the exception: it is known *at* lowering, so it rides on the `Ref` node — mirroring how Rust's HIR carries `Res` on paths but `TypeckResults` in a side-table.)
- **`Expr` / `ExprKind`** — `Lit`, `Ref(Resolution)`, `Call { callee, args }`, `Block { stmts, tail }`, and `Unsupported` (a spanned placeholder for forms outside the current frame).
- **`Stmt` / `StmtKind`** — `Let { binder, value }` (binder = the `LocalId` of a simple identifier pattern, `None` for a compound pattern not yet lowered) and `Expr` (an expression evaluated for effect).
- **`Lit`** — the syntactic kind only (`Int`/`Float`/`Str`/`Char`/`Bool`); the value is recovered from the span when needed (the interpreter parses it; the checker reads the text to split `""`/`EmptyString` from a non-empty `String`).
- **`Resolution`** moved here from `ck_resolve` (every variant is a `ck_hir` handle), re-exported as `ck_resolve::Resolution` so the resolver's surface is unchanged.

The lowering pass (`ck_resolve::lower`):

- `lower_body(root, &ResolvedBody) -> Body` walks the CST subtree, allocating owned nodes.
- **Resolution is reused, not recomputed:** each `PathExpr` looks up the resolution N3 already recorded (keyed by its head-name span) and hangs it on the `Ref` node.
- `let` binders are recovered by matching the binder's name span against the body's locals (N3 allocated them in source order).
- A `ParenExpr` is unwrapped (grouping carries no runtime meaning).

## Scope — the type checker's first frame, and no more

N6 lowers exactly the forms [TY2](../type-system/README.md) needs — literals, references, `let`, blocks, calls. Every other surface form (`for`, `if`, lambdas, …) lowers to a spanned `Unsupported`, keeping the tree **total** while a later slice grows the real node. This mirrors the runtime's "thin vertical, then thicken" rule: the front-end admits exactly what the next slice consumes. *(Later slices have since grown several of these real nodes: operators and record/list literals with the TY-construction slices, and `match` — `ExprKind::Match` + arm `Pattern`s, in [`lower/match_lower.rs`](../../../src/rust/crates/ck_resolve/src/lower/match_lower.rs) — with [TY7](../type-system/TY7-exhaustive-match-and-narrowing.md).)*

## Gating fixture

N6 emits no diagnostic — its gate is structural, exercised as `#[test]`s in [`lower.rs`](../../../src/rust/crates/ck_resolve/src/lower/mod.rs):

- a `let` + reference body round-trips to an owned tree, the `let` binds the right `LocalId`, and the trailing reference resolves to it;
- a call lowers to `Call` whose callee carries the resolution N3 computed and whose argument is the lowered literal;
- a parenthesized expression is unwrapped;
- an out-of-frame form (`if`) lowers to a spanned `Unsupported` — present, not dropped;
- **the projection invariant**: every node in a multi-statement body carries a non-empty source span.

## Deferred

Compound `let` patterns (only simple identifiers bind a `LocalId` today); every non-frame expression form; and any desugaring (no synthesized nodes yet, so every node currently maps to a literal CST span — the synthesized-node span-inheritance rule applies when desugaring lands). `ck_syntax` gained `Param::ty()` / `FnDecl::return_type()` only when [TY2](../type-system/README.md) consumes them — N6 lowers bodies, not signatures.
