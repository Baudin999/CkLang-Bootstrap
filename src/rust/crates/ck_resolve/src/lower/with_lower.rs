//! `with` / `with mut` expression lowering — split out of [`super`] (mod.rs)
//! to keep it under the R3 per-file line cap, the `operators.rs` precedent;
//! `impl Lowering` blocks over the same struct.

use ck_hir::{ExprId, ExprKind};
use ck_span::Span;
use ck_syntax::{SyntaxNode, WithExpr, WithMutExpr};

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
}
