//! Body lowering — the CST → owned-HIR projection.
//!
//! [`lower_body`] takes a name-resolved body (a function's body block or a
//! `const` initializer expression) and projects its CST subtree into an owned
//! [`ck_hir::Body`]. "The CST is what we wrote; the HIR is how it will run":
//! the resolver's CST + span-keyed side-tables stay the source-faithful view
//! the editor reads, while this owned tree is the lowered view the type checker
//! and runtime consume.
//!
//! This slice lowers the type checker's first frame — literals, references,
//! `let`, blocks, and calls. Every other surface form lowers to a spanned
//! [`ck_hir::ExprKind::Unsupported`], so the tree stays total and the
//! **projection invariant** holds (every node carries its source span); later
//! slices replace those placeholders as the front-end widens.
//!
//! Resolution is *reused, not recomputed*: name resolution (N3,
//! [`crate::bodies`]) already resolved every reference, keyed by its head-name
//! span; lowering looks each up and hangs it on the `Ref` node.

use std::collections::HashMap;

use ck_hir::{
    Body, BodyBuilder, ExprId, ExprKind, FieldInit, Interner, Lit, LocalId, Pattern, PatternKind,
    Resolution, Stmt, StmtKind, TypeId,
};
use ck_span::Span;
use ck_syntax::{
    CallExpr, CoercionExpr, LambdaExpr, LetStmt, ListExpr, LiteralExpr, MemberExpr, ParenExpr,
    PathExpr, RecordExpr, RecordExprField, SyntaxChild, SyntaxKind, SyntaxNode, TupleExpr,
    child_nodes,
};

use crate::bodies::ResolvedBody;

/// Surface-`if` lowering — the desugar to a two-arm `match`.
mod if_lower;
/// Loop lowering (MA1.1: `while<N>` / `for` / range).
mod loops_lower;
/// `match` / pattern lowering — split for the R3 per-file cap; `impl Lowering`
/// blocks over the same struct (mirroring `ck_syntax`'s `patterns.rs`). The same
/// split reason applies to every sibling lowering module below.
mod match_lower;
/// `trap` statement lowering (LC10).
mod nonlocal;
/// Operator lowering (binary / unary / type test).
mod operators;
pub(crate) use operators::op_token;
/// Bare-angle qualified trait-call lowering (`Trait<Args>::method`, §1b/debt #33).
mod qualified_call;
/// `with` / `with mut` lowering (LC3 / MA3c-2a).
mod with_lower;

/// Lower one resolved body's CST (`root` — a function body block or a `const`
/// initializer) into an owned [`Body`], attaching the resolutions `resolved`
/// computed for it. `interner` is the project handle interner — a member access
/// (`r.f`) interns its field name into a [`ck_hir::Symbol`] carried on the
/// `FieldAccess` node.
///
/// # Panics
/// Panics if the body's local id space is exhausted (more than `u32::MAX`
/// binders) — the same arena-index invariant [`BodyBuilder::alloc`] asserts for
/// expression ids.
#[must_use]
pub fn lower_body(
    root: &SyntaxNode,
    resolved: &ResolvedBody,
    src: &str,
    interner: &mut Interner,
) -> Body {
    lower_body_typed(root, resolved, src, interner, &HashMap::new())
}

/// [`lower_body`], but with the driver-settled **exotic-literal type map**
/// (`plan_literals` §5): each `TypedLit` token's span → the `(TypeId, bits)` the
/// settled `LiteralClaims` table resolved its claim to (`TypeId` the claimed
/// newtype, `bits` the `from_literal` const-fold's representation word, slice
/// 8d-i·b). A claimed literal whose span is in the map lowers to [`Lit::Typed`]
/// (self-typing to that newtype, carrying the folded word); one absent from the
/// map (an unregistered claim) lowers fail-soft to [`ExprKind::Unsupported`]. The
/// content-free [`lower_body`] passes an empty map, so no ordinary body ever
/// produces a `Typed` literal.
///
/// # Panics
/// Panics if the body's local id space is exhausted — see [`lower_body`].
#[must_use]
pub fn lower_body_typed<S: std::hash::BuildHasher>(
    root: &SyntaxNode,
    resolved: &ResolvedBody,
    src: &str,
    interner: &mut Interner,
    typed_literals: &HashMap<Span, (TypeId, i64), S>,
) -> Body {
    // Copy into a default-hasher map the non-generic `Lowering` borrows — a body
    // carries only a handful of exotic literals, so this is trivial and keeps the
    // 7 `impl Lowering` blocks free of a hasher type parameter.
    let owned: HashMap<Span, (TypeId, i64)> =
        typed_literals.iter().map(|(k, v)| (*k, *v)).collect();
    let mut cx = Lowering {
        builder: BodyBuilder::new(),
        resolved,
        src,
        interner,
        typed_literals: &owned,
        next_synthetic_local: u32::try_from(resolved.locals.len())
            .expect("ck_resolve: LocalId fits in u32"),
    };
    let root_id = cx.lower_expr(root);
    cx.builder.finish(root_id)
}

/// Per-body lowering state: the arena builder, the resolved body whose
/// resolutions are attached to `Ref` nodes and whose locals back `let` binders,
/// the source text a field-access name is read from, and the interner it is
/// interned through.
struct Lowering<'a> {
    builder: BodyBuilder,
    resolved: &'a ResolvedBody,
    src: &'a str,
    interner: &'a mut Interner,
    /// Each `TypedLit` token span → the claimed newtype's `(TypeId, folded bits)`
    /// (empty on the content-free path). Read by the `Literal` lowering arm to
    /// self-type an exotic literal and carry its representation word
    /// (`plan_literals` §5, slice 8d-i·b).
    typed_literals: &'a HashMap<Span, (TypeId, i64)>,
    /// The next [`LocalId`] index a desugar may claim — see
    /// [`Self::fresh_local`].
    next_synthetic_local: u32,
}

impl Lowering<'_> {
    /// Lower one expression-position node, returning its [`ExprId`].
    fn lower_expr(&mut self, node: &SyntaxNode) -> ExprId {
        let span = node.span;
        match node.kind {
            SyntaxKind::Literal => {
                let kind = self.lower_literal(node);
                self.builder.alloc(kind, span)
            }
            SyntaxKind::PathExpr => {
                let res = self.lookup_ref(node);
                self.builder.alloc(ExprKind::Ref(res), span)
            }
            SyntaxKind::CallExpr => self.lower_call(node, span),
            SyntaxKind::MemberExpr => self.lower_member(node, span),
            SyntaxKind::BinaryExpr => self.lower_binary(node, span),
            SyntaxKind::UnaryExpr => self.lower_unary(node, span),
            SyntaxKind::ListExpr => self.lower_list(node, span),
            SyntaxKind::TupleExpr => self.lower_tuple(node, span),
            SyntaxKind::IndexExpr => self.lower_index(node, span),
            SyntaxKind::CoercionExpr => self.lower_coercion(node, span),
            SyntaxKind::RecordExpr => self.lower_record(node, span),
            SyntaxKind::WithExpr => self.lower_with(node, span),
            SyntaxKind::WithMutExpr => self.lower_with_mut(node, span),
            SyntaxKind::TypeTestExpr => self.lower_type_test(node, span),
            SyntaxKind::Block => self.lower_block(node, span),
            SyntaxKind::MatchExpr => self.lower_match(node, span),
            // `if` is sugar for a two-arm `match` — the desugar, and why it is
            // a guard rather than `true` / `false` arms, is in `if_lower`.
            SyntaxKind::IfExpr => self.lower_if(node, span),
            SyntaxKind::WhileStmt => self.lower_while(node, span),
            SyntaxKind::ForStmt => self.lower_for(node, span),
            SyntaxKind::RangeExpr => self.lower_range(node, span),
            SyntaxKind::LambdaExpr => self.lower_lambda(node, span),
            // A grouping node carries no meaning of its own — unwrap one level.
            SyntaxKind::ParenExpr => match ParenExpr::from_node(node).and_then(|p| p.inner()) {
                Some(inner) => self.lower_expr(inner),
                None => self.builder.alloc(ExprKind::Unsupported, span),
            },
            _ => self.builder.alloc(ExprKind::Unsupported, span),
        }
    }

    /// Lower a `(p: T, …) => body` lambda to [`ExprKind::Lambda`]: each
    /// parameter is its binder, the local name resolution opened for it, and
    /// its node's span, where the checker reads its annotation. A parameter
    /// resolution bound no local for (a malformed one, already diagnosed)
    /// gets a fresh one, so no later parameter moves up a position.
    fn lower_lambda(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let Some(lambda) = LambdaExpr::from_node(node) else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        let params = lambda
            .params()
            .map(|p| {
                let local = p.name().and_then(|n| self.binder_for_span(n.span));
                (local.unwrap_or_else(|| self.fresh_local()), p.span())
            })
            .collect();
        let body = match lambda.body() {
            Some(b) => self.lower_expr(b),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        self.builder.alloc(ExprKind::Lambda { params, body }, span)
    }

    fn lower_call(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let call = CallExpr::from_node(node);
        // A `MemberExpr` callee is the method-call form `r.f(...)` — it lowers to
        // a `MethodCall` the method-sugar slice (TY5) closes with the receiver's
        // type in hand, not an ordinary value-callee `Call` (`lower_expr` would
        // synthesize a `FieldAccess` callee and conflate the two surfaces).
        if let Some(member) = call
            .and_then(|c| c.callee())
            .filter(|c| c.kind == SyntaxKind::MemberExpr)
            .and_then(MemberExpr::from_node)
        {
            return self.lower_method_call(member, call, span);
        }
        // The bare-angle qualified trait call `Trait<Args>::method(a, b)` (§1b,
        // debt #33) also lowers to a data-last `MethodCall`, routed into the same
        // TY5 → coherence dispatch (see `try_lower_qualified_trait_call`).
        if let Some(method_call) = self.try_lower_qualified_trait_call(node, call, span) {
            return method_call;
        }
        let callee = match call.and_then(|c| c.callee()) {
            Some(c) => self.lower_expr(c),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let args: Vec<ExprId> = match call {
            Some(c) => c.args().map(|a| self.lower_expr(a)).collect(),
            None => Vec::new(),
        };
        self.builder.alloc(ExprKind::Call { callee, args }, span)
    }

    /// Lower a method-call-sugar form `r.f(args…)` to [`ExprKind::MethodCall`].
    /// The receiver lowers recursively; the method **name** keeps its own span
    /// (TY5's `E0728` / `E0729` underline `.f`, not the whole call). A
    /// `MemberExpr` missing its receiver or field name (a parser-recovered
    /// malformed access) falls back to a spanned `Unsupported`, as the bare
    /// member-access path does.
    fn lower_method_call(
        &mut self,
        member: MemberExpr<'_>,
        call: Option<CallExpr<'_>>,
        span: Span,
    ) -> ExprId {
        let (Some(r), Some(name_tok)) = (member.receiver(), member.field_name()) else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        let receiver = self.lower_expr(r);
        let method = self.interner.intern(name_tok.text(self.src));
        let args: Vec<ExprId> = match call {
            Some(c) => c.args().map(|a| self.lower_expr(a)).collect(),
            None => Vec::new(),
        };
        self.builder.alloc(
            ExprKind::MethodCall {
                receiver,
                method,
                method_span: name_tok.span,
                args,
            },
            span,
        )
    }

    /// Lower a bare member access `r.f` to [`ExprKind::FieldAccess`], interning
    /// the field name. The receiver is lowered recursively; a malformed access
    /// missing its receiver or field name (the parser emitted E0051) keeps the
    /// node total by falling back to a spanned `Unsupported`. *Which* field the
    /// name binds — record field, trait-contributed field, or unknown (E0718)
    /// — is the type stage's job (`TY4c` / `TY6`), not lowering's.
    fn lower_member(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let member = MemberExpr::from_node(node);
        let receiver = member.and_then(|m| m.receiver());
        let field = member.and_then(|m| m.field_name());
        // `state.field` (owner, 2026-07-22): the field name was anchored at its
        // span to the actor's state-field local in name resolution, so this
        // reads it exactly as a bare state-field reference — no `FieldAccess`
        // over the `state` keyword, no state record type. The existing
        // actor-state desugar (`mut_lower`) then routes it to the frame slot.
        if receiver.map(|r| r.kind) == Some(SyntaxKind::StateExpr) {
            let res = field
                .and_then(|name| self.resolved.resolutions.get(&name.span).copied())
                .unwrap_or(Resolution::Unresolved);
            return self.builder.alloc(ExprKind::Ref(res), span);
        }
        match (receiver, field) {
            (Some(r), Some(name_tok)) => {
                let receiver = self.lower_expr(r);
                let field_name = self.interner.intern(name_tok.text(self.src));
                self.builder.alloc(
                    ExprKind::FieldAccess {
                        receiver,
                        field_name,
                    },
                    span,
                )
            }
            _ => self.builder.alloc(ExprKind::Unsupported, span),
        }
    }

    /// Lower a `[ … ]` list literal to [`ExprKind::List`], lowering each
    /// element expression in source order. The optional `::<Int, 12>`
    /// turbofish is *not* lowered here — it stays on the CST for the type
    /// stage to read, exactly as the numeric-literal turbofish does (the HIR
    /// records the element expressions; the element-type / size pin is a
    /// synth-time read off the span).
    fn lower_list(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let elements: Vec<ExprId> = match ListExpr::from_node(node) {
            Some(list) => list.elements().map(|e| self.lower_expr(e)).collect(),
            None => Vec::new(),
        };
        self.builder.alloc(ExprKind::List { elements }, span)
    }

    /// Lower a `(| … |)` structural tuple literal to [`ExprKind::Tuple`],
    /// lowering each component value expression in source order. Component
    /// labels are cosmetic (identity is by ordered component types, not by
    /// label — `docs/types.md`) and are `Ident` tokens skipped by the CST
    /// component walker, so nothing about them reaches the HIR.
    fn lower_tuple(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let components: Vec<ExprId> = match TupleExpr::from_node(node) {
            Some(tuple) => tuple.components().map(|c| self.lower_expr(c)).collect(),
            None => Vec::new(),
        };
        self.builder.alloc(ExprKind::Tuple { components }, span)
    }

    /// Lower a postfix `receiver[index]` (`IndexExpr`) to [`ExprKind::Index`].
    /// The node holds exactly two child expressions — the receiver then the
    /// index (the brackets are trivia the CST filters out) — each lowered
    /// recursively. A malformed access missing either child (parser-recovered
    /// `xs[]` / a dangling `[`) keeps the tree total with a spanned
    /// `Unsupported` in the empty slot, mirroring the record / with lowerings.
    fn lower_index(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let mut children = child_nodes(node);
        let receiver = match children.next() {
            Some(r) => self.lower_expr(r),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let index = match children.next() {
            Some(i) => self.lower_expr(i),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        self.builder
            .alloc(ExprKind::Index { receiver, index }, span)
    }

    /// Lower a `CoercionExpr` (`value::Type`) to [`ExprKind::Coerce`]: only the
    /// coerced value lowers here — the written target type is NOT a value, so it
    /// stays on the CST for the type stage to read off the node's span (the same
    /// span-keyed reader the literal / list coercion surfaces use, §1b). The
    /// value-vs-access split (§1b) needed no parser decision — a wrapped postfix
    /// receiver is always a value — so this arm is unconditionally a coercion.
    fn lower_coercion(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let value = match CoercionExpr::from_node(node).and_then(CoercionExpr::value) {
            Some(v) => self.lower_expr(v),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        self.builder.alloc(ExprKind::Coerce { value }, span)
    }

    /// Lower a `RecordExpr` to [`ExprKind::Record`]. The head [`PathExpr`]
    /// (when present) supplies the base type's resolution via [`Self::lookup_ref`]
    /// — the same head-span keyed lookup ordinary path references use; the
    /// anonymous brace form (the right of a `with`) has no head and lowers with
    /// `ty: None`. Each field lowers its value recursively; *which* field the
    /// name binds, completeness, and value typing are the type stage's job
    /// (`TY6`). The optional `::<…>` turbofish stays on the CST for that stage.
    fn lower_record(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let record = RecordExpr::from_node(node);
        let ty = record
            .and_then(|r| r.head())
            .map(|head| self.lookup_ref(head));
        let fields: Vec<FieldInit> = match record {
            Some(r) => r
                .fields()
                .filter_map(|f| self.lower_record_field(f))
                .collect(),
            None => Vec::new(),
        };
        self.builder.alloc(ExprKind::Record { ty, fields }, span)
    }

    /// Lower one `RecordExprField` (`name: value`) to a [`FieldInit`], interning
    /// the field name and recursively lowering the value. A field missing its
    /// name (parser-recovered) is dropped; a field missing its value keeps a
    /// spanned `Unsupported` value so the projection invariant holds.
    fn lower_record_field(&mut self, field: RecordExprField<'_>) -> Option<FieldInit> {
        let name_tok = field.name()?;
        let name = self.interner.intern(name_tok.text(self.src));
        let value = match field.value() {
            Some(v) => self.lower_expr(v),
            None => self.builder.alloc(ExprKind::Unsupported, name_tok.span),
        };
        Some(FieldInit {
            name,
            name_span: name_tok.span,
            value,
        })
    }

    fn lower_block(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let mut stmts = Vec::new();
        let mut tail = None;
        for item in child_nodes(node) {
            match item.kind {
                SyntaxKind::LetStmt => stmts.push(self.lower_let(item)),
                // Statement-shaped loops (`for` / `while<N>`, MA1.1b):
                // block-bodied (no `;`), evaluated for effect, NEVER the
                // block's tail (`docs/syntax.md` §Loops — iteration is a
                // statement; both loops are `Unit`). Lowered in
                // `loops_lower`.
                SyntaxKind::ForStmt | SyntaxKind::WhileStmt => {
                    stmts.push(self.lower_loop_stmt(item));
                }
                SyntaxKind::ExprStmt => {
                    let id = match child_nodes(item).next() {
                        Some(e) => self.lower_expr(e),
                        None => self.builder.alloc(ExprKind::Unsupported, item.span),
                    };
                    stmts.push(Stmt {
                        kind: StmtKind::Expr(id),
                        span: item.span,
                    });
                }
                // `return <expr>?;` — the optional value lowers like any
                // expression; a bare `return;` carries `None`. The surface
                // check + branch termination are the type checker's (TY8).
                SyntaxKind::ReturnStmt => {
                    let value = child_nodes(item).next().map(|e| self.lower_expr(e));
                    stmts.push(Stmt {
                        kind: StmtKind::Return(value),
                        span: item.span,
                    });
                }
                // `trap (pat) { body }` — the binder local (if any) and the
                // body block; the binder's declared type is re-read off the CST
                // at check time (TY8), so lowering carries only its `LocalId`.
                SyntaxKind::TrapStmt => stmts.push(self.lower_trap(item)),
                // `defer <expr>;` — the expression lowers here; the scope-exit
                // scheduling (both paths) is the lowering pass's (LC10).
                SyntaxKind::DeferStmt => {
                    let expr = match child_nodes(item).next() {
                        Some(e) => self.lower_expr(e),
                        None => self.builder.alloc(ExprKind::Unsupported, item.span),
                    };
                    let kind = StmtKind::Defer(expr);
                    stmts.push(Stmt {
                        kind,
                        span: item.span,
                    });
                }
                // A bare expression (no trailing `;`) is the block's value.
                _ => tail = Some(self.lower_expr(item)),
            }
        }
        self.builder.alloc(ExprKind::Block { stmts, tail }, span)
    }

    /// Lower a `let <pattern> = <value>;`. Destructuring is a **language
    /// primitive**: the binder is the full [`Pattern`] a match arm binds (lowered
    /// through the shared [`Self::lower_pattern`]), not a single extracted
    /// [`LocalId`] — so `let x = e`, `let Point { x, y } = p`, and
    /// `let [a, ..rest] = xs` all carry their shape into the HIR. A missing
    /// pattern (parser recovery) falls back to a spanned placeholder so the tree
    /// stays total; the type stage checks irrefutability (E0731).
    fn lower_let(&mut self, node: &SyntaxNode) -> Stmt {
        let let_stmt = LetStmt::from_node(node);
        let value = match let_stmt.and_then(|l| l.value()) {
            Some(v) => self.lower_expr(v),
            None => self.builder.alloc(ExprKind::Unsupported, node.span),
        };
        let pattern = match let_stmt.and_then(|l| l.pattern()) {
            Some(p) => self.lower_pattern(p),
            None => Pattern {
                kind: PatternKind::Other,
                span: node.span,
            },
        };
        // A `let mut x = e` binder is a mutable (`uniq`) local — the type stage
        // reads this to admit a `with mut` rebind on it (`docs/syntax.md` ·
        // "Mutation"). A parser-recovered `let` (no CST node) is immutable.
        let mutable = let_stmt.is_some_and(|l| l.is_mut());
        Stmt {
            kind: StmtKind::Let {
                pattern,
                value,
                mutable,
            },
            span: node.span,
        }
    }

    /// The [`LocalId`] the resolver allocated for a binder whose name token is
    /// at `name_span`. N3 allocated one local per binder in source order, keyed
    /// by its name span (the same key [`Self::let_binder`] matches against), so
    /// a pattern binder resolves to its local in one scan. `None` for a name
    /// the resolver never bound (a parser-recovered or unresolved pattern).
    /// A fresh [`LocalId`] for a **desugar's own binder** — one no source
    /// binder can collide with, because the resolver (N3) allocated its locals
    /// densely from 0 and this counter starts past the end of that list.
    ///
    /// Nothing needs to be appended to [`ResolvedBody::locals`]: that list is
    /// the *source* binders, keyed by name span for the readers that look a
    /// binder up by where it was written ([`Self::binder_for_span`],
    /// `ck_types`' param binding). A synthetic local has no name span and is
    /// never looked up that way — it is reached only through the `LocalId` the
    /// desugar hands out. Downstream sizing already accounts for it: the type
    /// stage takes its slot count from the HIR's binder high-water mark
    /// (`ck_types::prepared_body`), and `ck_lower::lower::synthetic` allocates
    /// its own temps above every binder the HIR body carries.
    fn fresh_local(&mut self) -> LocalId {
        let local = LocalId(self.next_synthetic_local);
        self.next_synthetic_local += 1;
        local
    }

    fn binder_for_span(&self, name_span: Span) -> Option<LocalId> {
        let index = self
            .resolved
            .locals
            .iter()
            .position(|l| l.span == name_span)?;
        Some(LocalId(
            u32::try_from(index).expect("ck_resolve: LocalId fits in u32"),
        ))
    }

    /// Lower a `Literal` CST node to its [`ExprKind`]. Ordinary literal tokens
    /// map by kind ([`lit_of_token`]); an exotic `TypedLit` self-types to the
    /// claim's `TypeId` via the driver-settled map (`plan_literals` §5),
    /// fail-soft to [`ExprKind::Unsupported`] when its claim is unregistered.
    fn lower_literal(&self, node: &SyntaxNode) -> ExprKind {
        let Some(kind) = LiteralExpr::from_node(node).and_then(|l| l.token_kind()) else {
            return ExprKind::Unsupported;
        };
        if kind == SyntaxKind::TypedLit {
            return typed_lit_span(node)
                .and_then(|s| self.typed_literals.get(&s).copied())
                .map_or(ExprKind::Unsupported, |(tid, bits)| {
                    ExprKind::Lit(Lit::Typed(tid, bits))
                });
        }
        lit_of_token(kind).map_or(ExprKind::Unsupported, ExprKind::Lit)
    }

    /// The resolution name resolution recorded for a path node, looked up by
    /// its head-name span (the key it uses). A path with no recorded
    /// resolution — e.g. a deferred data-variant access — lowers as
    /// [`Resolution::Unresolved`].
    fn lookup_ref(&self, node: &SyntaxNode) -> Resolution {
        PathExpr::from_node(node)
            .and_then(|p| p.head())
            .and_then(|head| self.resolved.resolutions.get(&head.span).copied())
            .unwrap_or(Resolution::Unresolved)
    }
}

/// The span of a `Literal` node's `TypedLit` token — the key the driver's
/// exotic-literal type map is built against (the lexer's side-record span).
fn typed_lit_span(node: &SyntaxNode) -> Option<Span> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::TypedLit => Some(t.span),
        _ => None,
    })
}

/// Map a literal token kind to its HIR [`Lit`] kind; `None` for a non-literal.
fn lit_of_token(kind: SyntaxKind) -> Option<Lit> {
    Some(match kind {
        SyntaxKind::IntLit => Lit::Int,
        SyntaxKind::FloatLit => Lit::Float,
        SyntaxKind::StringLit => Lit::Str,
        SyntaxKind::PatternLit => Lit::Pattern,
        SyntaxKind::CharLit => Lit::Char,
        SyntaxKind::TrueKw | SyntaxKind::FalseKw => Lit::Bool,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
