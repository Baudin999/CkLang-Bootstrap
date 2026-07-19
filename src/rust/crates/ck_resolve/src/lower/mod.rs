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

use ck_hir::{
    Body, BodyBuilder, ExprId, ExprKind, FieldInit, Interner, Lit, LocalId, Pattern, PatternKind,
    Resolution, Stmt, StmtKind,
};
use ck_span::Span;
use ck_syntax::{
    CallExpr, CoercionExpr, LetStmt, ListExpr, LiteralExpr, MemberExpr, ParenExpr, PathExpr,
    RecordExpr, RecordExprField, SpawnExpr, SyntaxKind, SyntaxNode, TupleExpr, child_nodes,
};

use crate::bodies::ResolvedBody;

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
/// Bare-angle qualified trait-call lowering (`Trait<Args>::method`, §1b/debt #33).
mod qualified_call;
/// `with` / `with mut` lowering (LC3 / MA3c-2a).
mod with_lower;

/// Lower one resolved body's CST (`root` — a function body block or a `const`
/// initializer) into an owned [`Body`], attaching the resolutions `resolved`
/// computed for it. `interner` is the project handle interner — a member access
/// (`r.f`) interns its field name into a [`ck_hir::Symbol`] carried on the
/// `FieldAccess` node.
#[must_use]
pub fn lower_body(
    root: &SyntaxNode,
    resolved: &ResolvedBody,
    src: &str,
    interner: &mut Interner,
) -> Body {
    let mut cx = Lowering {
        builder: BodyBuilder::new(),
        resolved,
        src,
        interner,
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
}

impl Lowering<'_> {
    /// Lower one expression-position node, returning its [`ExprId`].
    fn lower_expr(&mut self, node: &SyntaxNode) -> ExprId {
        let span = node.span;
        match node.kind {
            SyntaxKind::Literal => {
                let kind = LiteralExpr::from_node(node)
                    .and_then(|l| l.token_kind())
                    .and_then(lit_of_token)
                    .map_or(ExprKind::Unsupported, ExprKind::Lit);
                self.builder.alloc(kind, span)
            }
            SyntaxKind::PathExpr => {
                let res = self.lookup_ref(node);
                self.builder.alloc(ExprKind::Ref(res), span)
            }
            SyntaxKind::CallExpr => self.lower_call(node, span),
            SyntaxKind::SpawnExpr => self.lower_spawn(node, span),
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
            SyntaxKind::WhileStmt => self.lower_while(node, span),
            SyntaxKind::ForStmt => self.lower_for(node, span),
            SyntaxKind::RangeExpr => self.lower_range(node, span),
            // A grouping node carries no meaning of its own — unwrap one level.
            SyntaxKind::ParenExpr => match ParenExpr::from_node(node).and_then(|p| p.inner()) {
                Some(inner) => self.lower_expr(inner),
                None => self.builder.alloc(ExprKind::Unsupported, span),
            },
            _ => self.builder.alloc(ExprKind::Unsupported, span),
        }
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

    /// Lower an actor spawn expression `<Actor>::spawn(args)` to
    /// [`ExprKind::Spawn`]. Only the argument expressions are lowered here; the
    /// target actor path is **not** lowered to a value `Ref` (an actor name is
    /// not a value — the four-symbol grammar gives actors no value form), it is
    /// manifest-read off the CST by the type stage which lifts it to
    /// `Actor<T>` and checks the args against the target's `spawn` slot (E0738
    /// on a non-actor target). A malformed spawn missing its arg list (the
    /// parser already diagnosed with E0126) lowers to zero args.
    fn lower_spawn(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let args: Vec<ExprId> = match SpawnExpr::from_node(node) {
            Some(spawn_expr) => spawn_expr.args().map(|a| self.lower_expr(a)).collect(),
            None => Vec::new(),
        };
        self.builder.alloc(ExprKind::Spawn { args }, span)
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
mod tests {
    use super::*;
    use crate::{FileRole, ModuleFile, ProjectEffectTable, link_project, resolve_module_bodies};
    use ck_hir::{Interner, ItemRef};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;
    use ck_syntax::{DeclHead, child_nodes};

    /// Run the real N1→link→N3 pipeline on one page, then lower the first
    /// function's body block (which pairs with `bodies[0]`). Returns the
    /// lowered body and the populated interner (so a test can resolve an
    /// interned field name back to its source text).
    fn lower_first_fn_with_interner(src: &str) -> (Body, Interner) {
        let file = FileId(0);
        let parsed = parse(file, lex(file, src));
        let mut interner = Interner::new();
        let linked = link_project(
            [ModuleFile {
                tree: &parsed.tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        assert!(
            linked.diagnostics.is_empty(),
            "link: {:?}",
            linked.diagnostics
        );
        let (_, scope) = linked.modules.iter().next().expect("one module");
        let effects = ProjectEffectTable::default();
        let resolved = resolve_module_bodies(
            &parsed.tree,
            src,
            scope,
            &linked.modules,
            &effects,
            &mut interner,
        );
        assert!(
            resolved.diagnostics.is_empty(),
            "resolve: {:?}",
            resolved.diagnostics
        );
        let body_node = child_nodes(&parsed.tree)
            .find_map(|n| match DeclHead::from_node(n) {
                Some(DeclHead::Fn(f)) => f.body(),
                _ => None,
            })
            .expect("a fn body block");
        let body = lower_body(body_node, &resolved.bodies[0], src, &mut interner);
        (body, interner)
    }

    /// As [`lower_first_fn_with_interner`], discarding the interner — the shape
    /// the existing tests use. `pub(crate)` so the [`super::match_lower`] test
    /// module reuses the same one-page pipeline harness.
    pub(crate) fn lower_first_fn(src: &str) -> Body {
        lower_first_fn_with_interner(src).0
    }

    /// The block at the body's root: its statements and trailing expression.
    /// `pub(crate)` for the [`super::match_lower`] test module (see above).
    pub(crate) fn root_block(body: &Body) -> (&[Stmt], Option<ExprId>) {
        match &body.expr(body.root()).kind {
            ExprKind::Block { stmts, tail } => (stmts, *tail),
            other => panic!("body root should be a block, got {other:?}"),
        }
    }

    #[test]
    fn lowers_literal_let_and_trailing_reference() {
        // `let x = 1; x` — a Let (binder + Int literal) then a trailing Ref to x.
        let body = lower_first_fn("mod M\nfn f() -> Int { let x = 1; x }\n");
        let (stmts, tail) = root_block(&body);
        assert_eq!(stmts.len(), 1);
        let StmtKind::Let { pattern, value, .. } = &stmts[0].kind else {
            panic!("expected a let, got {:?}", stmts[0].kind);
        };
        let value = *value;
        assert_eq!(
            pattern.kind,
            PatternKind::Binder(LocalId(0)),
            "let binds the first local through the shared pattern primitive",
        );
        assert_eq!(body.expr(value).kind, ExprKind::Lit(Lit::Int));
        let tail = tail.expect("a trailing expression");
        assert_eq!(
            body.expr(tail).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "trailing `x` resolves to the let binder",
        );
    }

    #[test]
    fn lowers_call_with_a_literal_argument() {
        // `g(1)` — a call whose callee resolves to the module fn `g`.
        let body = lower_first_fn("mod M\nfn f() -> Int { g(1) }\n\nfn g(n: Int) -> Int { n }\n");
        let (_, tail) = root_block(&body);
        let ExprKind::Call { callee, args } = &body.expr(tail.expect("trailing call")).kind else {
            panic!("expected a call");
        };
        assert!(
            matches!(
                body.expr(*callee).kind,
                ExprKind::Ref(Resolution::Item(ItemRef::Fn(_)))
            ),
            "callee resolves to fn g",
        );
        assert_eq!(args.len(), 1);
        assert_eq!(body.expr(args[0]).kind, ExprKind::Lit(Lit::Int));
    }

    #[test]
    fn parentheses_are_unwrapped() {
        // `(1)` lowers to the literal directly — no grouping node survives.
        let body = lower_first_fn("mod M\nfn f() -> Int { (1) }\n");
        let (_, tail) = root_block(&body);
        assert_eq!(
            body.expr(tail.expect("trailing expr")).kind,
            ExprKind::Lit(Lit::Int)
        );
    }

    #[test]
    fn lowers_list_literal_elements() {
        // `[1, 2, 3]` lowers to `ExprKind::List` holding the three element
        // literals in order; the `::<…>` turbofish (when present) is not an
        // element and stays on the CST for the type stage.
        let body = lower_first_fn("mod M\nfn f() -> Int { [1, 2, 3] }\n");
        let (_, tail) = root_block(&body);
        let ExprKind::List { elements } = &body.expr(tail.expect("trailing list")).kind else {
            panic!("expected a list literal");
        };
        assert_eq!(elements.len(), 3);
        for e in elements {
            assert_eq!(body.expr(*e).kind, ExprKind::Lit(Lit::Int));
        }
    }

    #[test]
    fn lowers_empty_list_literal() {
        // `[]` lowers to an `ExprKind::List` with no elements — no longer the
        // `Unsupported` placeholder it was before the literals slice.
        let body = lower_first_fn("mod M\nfn f() -> Int { [] }\n");
        let (_, tail) = root_block(&body);
        let ExprKind::List { elements } = &body.expr(tail.expect("trailing list")).kind else {
            panic!("expected a list literal");
        };
        assert!(elements.is_empty());
    }

    #[test]
    fn unlowered_form_becomes_a_spanned_placeholder() {
        // `if` is outside this slice's frame: it lowers to Unsupported, but is
        // still a real spanned node — nothing is silently dropped.
        let body = lower_first_fn("mod M\nfn f() -> Int { if true { 1 } else { 0 } }\n");
        let (_, tail) = root_block(&body);
        let tail = tail.expect("trailing if-expr");
        assert_eq!(body.expr(tail).kind, ExprKind::Unsupported);
        assert!(body.expr(tail).span.start < body.expr(tail).span.end);
    }

    /// A desugared operator's `(method-name, receiver, args)` off `MethodCall` `id`.
    fn desugared<'a>(
        body: &'a Body,
        interner: &'a Interner,
        id: ExprId,
    ) -> (&'a str, ExprId, &'a [ExprId]) {
        let ExprKind::MethodCall {
            method,
            receiver,
            args,
            ..
        } = &body.expr(id).kind
        else {
            panic!("expected MethodCall, got {:?}", body.expr(id).kind);
        };
        (interner.resolve(*method), *receiver, args)
    }

    #[test]
    fn lowers_arithmetic_binary_op() {
        // `1 + 2` → data-last `add(receiver = 2, args = [1])`; no `BinaryOp` node.
        let (body, interner) = lower_first_fn_with_interner("mod M\nfn f() -> Int { 1 + 2 }\n");
        let (_, tail) = root_block(&body);
        let (m, recv, args) = desugared(&body, &interner, tail.expect("tail"));
        assert_eq!(m, "add");
        assert_eq!(body.expr(recv).kind, ExprKind::Lit(Lit::Int));
        assert_eq!(body.expr(args[0]).kind, ExprKind::Lit(Lit::Int));
    }

    #[test]
    fn lowers_each_comparison_op() {
        for (op, expected) in [
            ("==", "equals"),
            ("!=", "not_equals"),
            ("<", "lt"),
            ("<=", "le"),
            (">", "gt"),
            (">=", "ge"),
        ] {
            let (body, interner) =
                lower_first_fn_with_interner(&format!("mod M\nfn f() -> Int {{ 1 {op} 2 }}\n"));
            let (_, tail) = root_block(&body);
            let (m, ..) = desugared(&body, &interner, tail.expect("tail"));
            assert_eq!(m, expected, "operator `{op}`");
        }
    }

    #[test]
    fn lowers_unary_negation() {
        let (body, interner) = lower_first_fn_with_interner("mod M\nfn f() -> Int { -5 }\n");
        let (_, tail) = root_block(&body);
        let (m, recv, args) = desugared(&body, &interner, tail.expect("tail"));
        assert_eq!(m, "neg");
        assert!(args.is_empty());
        assert_eq!(body.expr(recv).kind, ExprKind::Lit(Lit::Int));
    }

    #[test]
    fn every_node_carries_a_real_span() {
        // The projection invariant: every lowered node maps back to source.
        let body = lower_first_fn(
            "mod M\nfn f(a: Int) -> Int { let b = a; g(b) }\n\nfn g(n: Int) -> Int { n }\n",
        );
        assert!(
            body.iter().all(|e| e.span.start < e.span.end),
            "every HIR node must carry a non-empty source span",
        );
    }

    #[test]
    fn lowers_member_access_to_field_access() {
        // `p.x` — a bare member access lowers to FieldAccess: the receiver is a
        // Ref to the param local, and the interned field name is `x`.
        let (body, interner) = lower_first_fn_with_interner("mod M\nfn f(p: Int) -> Int { p.x }\n");
        let (_, tail) = root_block(&body);
        let ExprKind::FieldAccess {
            receiver,
            field_name,
        } = body.expr(tail.expect("trailing member access")).kind
        else {
            panic!(
                "expected FieldAccess, got {:?}",
                body.expr(tail.unwrap()).kind
            );
        };
        assert_eq!(interner.resolve(field_name), "x", "field name is interned");
        assert_eq!(
            body.expr(receiver).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "receiver lowers to a Ref to the param local",
        );
    }

    #[test]
    fn lowers_record_literal() {
        // `Point { x: 1, y: 2 }` lowers to `ExprKind::Record`: the head resolves
        // to the record type, and the two field initializers carry interned
        // names and literal values in source order.
        let (body, interner) = lower_first_fn_with_interner(
            "mod M\nrecord Point { x: Int, y: Int }\nfn f() -> Int { Point { x: 1, y: 2 } }\n",
        );
        let (_, tail) = root_block(&body);
        let ExprKind::Record { ty, fields } = &body.expr(tail.expect("trailing record")).kind
        else {
            panic!("expected a Record, got {:?}", body.expr(tail.unwrap()).kind);
        };
        assert!(
            matches!(ty, Some(Resolution::Item(ItemRef::Type(_)))),
            "head resolves to the record type, got {ty:?}",
        );
        assert_eq!(fields.len(), 2);
        assert_eq!(interner.resolve(fields[0].name), "x");
        assert_eq!(interner.resolve(fields[1].name), "y");
        assert_eq!(body.expr(fields[0].value).kind, ExprKind::Lit(Lit::Int));
    }

    #[test]
    fn lowers_with_override() {
        // `p with { x: 3 }` lowers to `ExprKind::With`: the base is a Ref to the
        // local `p`, the value is a headless (anonymous) Record holding `x: 3`.
        let body = lower_first_fn(
            "mod M\nrecord Point { x: Int }\nfn f(p: Point) -> Point { p with { x: 3 } }\n",
        );
        let (_, tail) = root_block(&body);
        let ExprKind::With { base, value } = body.expr(tail.expect("trailing with")).kind else {
            panic!("expected a With, got {:?}", body.expr(tail.unwrap()).kind);
        };
        assert_eq!(
            body.expr(base).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "base is the param local",
        );
        let ExprKind::Record { ty, fields } = &body.expr(value).kind else {
            panic!("with value should be an anonymous Record");
        };
        assert!(ty.is_none(), "anonymous brace has no head type");
        assert_eq!(fields.len(), 1);
    }

    #[test]
    fn lowers_with_projection() {
        // `Public {} with wide` lowers to `ExprKind::With`: the base is the
        // projection-target shell `Public {}` (a head Record with no fields),
        // the value is a Ref to the source local `wide`.
        let body = lower_first_fn(
            "mod M\nrecord Public { id: Int }\nrecord Wide { id: Int, extra: Int }\n\
             fn f(wide: Wide) -> Public { Public {} with wide }\n",
        );
        let (_, tail) = root_block(&body);
        let ExprKind::With { base, value } = body.expr(tail.expect("trailing with")).kind else {
            panic!("expected a With, got {:?}", body.expr(tail.unwrap()).kind);
        };
        let ExprKind::Record { ty, fields } = &body.expr(base).kind else {
            panic!("projection base should be a head Record shell");
        };
        assert!(
            matches!(ty, Some(Resolution::Item(ItemRef::Type(_)))),
            "projection target resolves to the record type",
        );
        assert!(
            fields.is_empty(),
            "the `Public {{}}` shell supplies no fields"
        );
        assert!(
            matches!(body.expr(value).kind, ExprKind::Ref(Resolution::Local(_))),
            "projection source is the `wide` local",
        );
    }

    #[test]
    fn method_call_lowers_to_method_call_node() {
        // `p.f(1)` is the method-call form: it lowers to a `MethodCall` node
        // (TY5's surface), NOT a `Call` over a `FieldAccess` callee — a method
        // call never collapses into "field-access used as a callee". The
        // receiver is the param local, the method name is interned, and the one
        // argument is carried.
        let (body, interner) =
            lower_first_fn_with_interner("mod M\nfn f(p: Int) -> Int { p.f(1) }\n");
        let (_, tail) = root_block(&body);
        let ExprKind::MethodCall {
            receiver,
            method,
            method_span,
            args,
        } = &body.expr(tail.expect("trailing method call")).kind
        else {
            panic!(
                "expected MethodCall, got {:?}",
                body.expr(tail.unwrap()).kind
            );
        };
        assert_eq!(interner.resolve(*method), "f", "method name is interned");
        assert_eq!(
            body.expr(*receiver).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0))),
            "receiver lowers to a Ref to the param local",
        );
        assert!(
            method_span.start < method_span.end,
            "the method name carries a real source span",
        );
        assert_eq!(args.len(), 1);
    }
}
