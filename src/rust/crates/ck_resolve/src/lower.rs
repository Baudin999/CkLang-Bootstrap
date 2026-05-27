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

use ck_hir::{Body, BodyBuilder, ExprId, ExprKind, Lit, LocalId, Resolution, Stmt, StmtKind};
use ck_span::Span;
use ck_syntax::{
    CallExpr, LetStmt, LiteralExpr, ParenExpr, Pat, PathExpr, SyntaxKind, SyntaxNode, child_nodes,
    classify_pat,
};

use crate::bodies::ResolvedBody;

/// Lower one resolved body's CST (`root` — a function body block or a `const`
/// initializer) into an owned [`Body`], attaching the resolutions `resolved`
/// computed for it.
#[must_use]
pub fn lower_body(root: &SyntaxNode, resolved: &ResolvedBody) -> Body {
    let mut cx = Lowering {
        builder: BodyBuilder::new(),
        resolved,
    };
    let root_id = cx.lower_expr(root);
    cx.builder.finish(root_id)
}

/// Per-body lowering state: the arena builder plus the resolved body whose
/// resolutions are attached to `Ref` nodes and whose locals back `let` binders.
struct Lowering<'a> {
    builder: BodyBuilder,
    resolved: &'a ResolvedBody,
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
            SyntaxKind::Block => self.lower_block(node, span),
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

    fn lower_block(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let mut stmts = Vec::new();
        let mut tail = None;
        for item in child_nodes(node) {
            match item.kind {
                SyntaxKind::LetStmt => stmts.push(self.lower_let(item)),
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
                // A bare expression (no trailing `;`) is the block's value.
                _ => tail = Some(self.lower_expr(item)),
            }
        }
        self.builder.alloc(ExprKind::Block { stmts, tail }, span)
    }

    fn lower_let(&mut self, node: &SyntaxNode) -> Stmt {
        let let_stmt = LetStmt::from_node(node);
        let value = match let_stmt.and_then(|l| l.value()) {
            Some(v) => self.lower_expr(v),
            None => self.builder.alloc(ExprKind::Unsupported, node.span),
        };
        let binder = let_stmt.and_then(|l| self.let_binder(l));
        Stmt {
            kind: StmtKind::Let { binder, value },
            span: node.span,
        }
    }

    /// The [`LocalId`] a `let`'s simple identifier pattern binds, found by
    /// matching the binder's name span against the body's locals (N3 allocated
    /// them in source order). A compound pattern is not lowered this slice and
    /// yields `None`.
    fn let_binder(&self, let_stmt: LetStmt<'_>) -> Option<LocalId> {
        let pat = let_stmt.pattern()?;
        let Pat::Ident(ident) = classify_pat(pat) else {
            return None;
        };
        let name_span = ident.name()?.span;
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
    /// function's body block (which pairs with `bodies[0]`).
    fn lower_first_fn(src: &str) -> Body {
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
        lower_body(body_node, &resolved.bodies[0])
    }

    /// The block at the body's root: its statements and trailing expression.
    fn root_block(body: &Body) -> (&[Stmt], Option<ExprId>) {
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
        let StmtKind::Let { binder, value } = stmts[0].kind else {
            panic!("expected a let, got {:?}", stmts[0].kind);
        };
        assert_eq!(binder, Some(LocalId(0)), "let binds the first local");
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
    fn unlowered_form_becomes_a_spanned_placeholder() {
        // `if` is outside this slice's frame: it lowers to Unsupported, but is
        // still a real spanned node — nothing is silently dropped.
        let body = lower_first_fn("mod M\nfn f() -> Int { if true { 1 } else { 0 } }\n");
        let (_, tail) = root_block(&body);
        let tail = tail.expect("trailing if-expr");
        assert_eq!(body.expr(tail).kind, ExprKind::Unsupported);
        assert!(body.expr(tail).span.start < body.expr(tail).span.end);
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
}
