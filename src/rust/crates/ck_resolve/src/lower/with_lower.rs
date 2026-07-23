//! `with` / `with mut` expression lowering — split out of [`super`] (mod.rs)
//! to keep it under the R3 per-file line cap, the `operators.rs` precedent;
//! `impl Lowering` blocks over the same struct.

use ck_hir::{ExprId, ExprKind, Resolution, Stmt, StmtKind};
use ck_span::Span;
use ck_syntax::{RecordExpr, SyntaxKind, SyntaxNode, WithExpr, WithMutExpr};

use super::Lowering;

impl Lowering<'_> {
    /// Lower a `WithExpr` to [`ExprKind::With`], lowering the two operands in
    /// source order (left then right) before allocating the parent — the
    /// override / projection routing is the type stage's job (`TY6`). A missing
    /// operand (parser-recovered) keeps a spanned `Unsupported` so the tree
    /// stays total.
    pub(super) fn lower_with(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let with = WithExpr::from_node(node);
        let base = match with.and_then(|w| w.base()) {
            Some(b) => self.lower_expr(b),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let value = match with.and_then(|w| w.value()) {
            Some(v) => self.lower_expr(v),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        self.builder.alloc(ExprKind::With { base, value }, span)
    }

    /// Lower a `WithMutExpr` to [`ExprKind::WithMut`], lowering the two
    /// operands in source order (target then value) — the
    /// [`Self::lower_with`] shape for the in-place mutation form. Whether the
    /// target is a mutable (`uniq`) binding is downstream's job; a missing
    /// operand (parser-recovered) keeps a spanned `Unsupported` so the tree
    /// stays total.
    pub(super) fn lower_with_mut(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let with_mut = WithMutExpr::from_node(node);
        // `state with mut { f: v, … }` (owner, 2026-07-22): desugar to a per-field
        // in-place store over the actor's state-field locals — `f with mut v` for
        // each override — exactly the bare-field mutation the existing actor-state
        // desugar (`mut_lower`) lowers. No `state` record value, no whole-record
        // rebind.
        if with_mut.and_then(|w| w.target()).map(|t| t.kind) == Some(SyntaxKind::StateExpr) {
            return self.lower_state_with_mut(with_mut, span);
        }
        let target = match with_mut.and_then(|w| w.target()) {
            Some(t) => self.lower_expr(t),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        let value = match with_mut.and_then(|w| w.value()) {
            Some(v) => self.lower_expr(v),
            None => self.builder.alloc(ExprKind::Unsupported, span),
        };
        self.builder
            .alloc(ExprKind::WithMut { target, value }, span)
    }

    /// Lower `state with mut { f: v, … }` to one in-place store per override
    /// field (owner, 2026-07-22). Each `f` was anchored at its span to the
    /// actor's state-field local in name resolution, so it lowers to
    /// `WithMut { target: Ref(state-field-local), value: v }` — the same node
    /// the bare `f with mut v` produces, which `mut_lower` routes to the frame
    /// slot. One override yields that single `WithMut`; several yield a `Block`
    /// of them (evaluated for effect, `Unit`); a malformed brace yields a
    /// spanned `Unsupported` so the tree stays total.
    fn lower_state_with_mut(&mut self, with_mut: Option<WithMutExpr<'_>>, span: Span) -> ExprId {
        let Some(rec) = with_mut
            .and_then(|w| w.value())
            .and_then(RecordExpr::from_node)
        else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        let mut stores: Vec<ExprId> = Vec::new();
        for field in rec.fields() {
            let res = field
                .name()
                .and_then(|n| self.resolved.resolutions.get(&n.span).copied())
                .unwrap_or(Resolution::Unresolved);
            let target = self.builder.alloc(ExprKind::Ref(res), span);
            let value = match field.value() {
                Some(v) => self.lower_expr(v),
                None => self.builder.alloc(ExprKind::Unsupported, span),
            };
            stores.push(
                self.builder
                    .alloc(ExprKind::WithMut { target, value }, span),
            );
        }
        match stores.len() {
            0 => self.builder.alloc(ExprKind::Unsupported, span),
            1 => stores[0],
            _ => {
                let stmts = stores
                    .into_iter()
                    .map(|id| Stmt {
                        kind: StmtKind::Expr(id),
                        span,
                    })
                    .collect();
                self.builder
                    .alloc(ExprKind::Block { stmts, tail: None }, span)
            }
        }
    }
}
