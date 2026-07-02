//! `trap` lowering (LC10's front-end half) — split out of `mod.rs` so it
//! stays under the R3 per-file line cap, mirroring `match_lower.rs`. The
//! methods are an `impl Lowering` block over the same struct.

use ck_hir::{ExprKind, LocalId, Stmt, StmtKind};
use ck_syntax::{Pat, SyntaxNode, TrapStmt, TypeAssertPattern, classify_pat};

use super::Lowering;

impl Lowering<'_> {
    /// Lower a `trap (pat) { body }` statement. The body block lowers like any
    /// block expression; the binder is the [`LocalId`] of the trap pattern's
    /// identifier (`e` in `trap(e: T)` / `trap(e: _)`), or `None` for the
    /// binder-less catch-all `trap(_)`. The binder's declared type is re-read
    /// at check time (TY8), so lowering carries only the local.
    pub(super) fn lower_trap(&mut self, node: &SyntaxNode) -> Stmt {
        let trap = TrapStmt::from_node(node);
        let body = match trap.and_then(|c| c.body()) {
            Some(b) => self.lower_expr(b),
            None => self.builder.alloc(ExprKind::Unsupported, node.span),
        };
        let binder = trap
            .and_then(|c| c.pattern())
            .and_then(|pat| self.trap_binder(pat));
        Stmt {
            kind: StmtKind::Trap { binder, body },
            span: node.span,
        }
    }

    /// The [`LocalId`] a trap pattern binds. A `trap(e: T)` binder is a
    /// [`TypeAssertPattern`] wrapping the identifier `e`; a typeless `trap(e)`
    /// is a bare [`Pat::Ident`] (the anonymous form TY8 rejects, still bound so
    /// body references resolve); a `trap(_)` wildcard binds nothing.
    fn trap_binder(&self, pat: &SyntaxNode) -> Option<LocalId> {
        match classify_pat(pat) {
            Pat::Ident(ident) => self.binder_for_span(ident.name()?.span),
            Pat::TypeAssert(t) => {
                let Pat::Ident(ident) = classify_pat(TypeAssertPattern::inner(&t)?) else {
                    return None;
                };
                self.binder_for_span(ident.name()?.span)
            }
            _ => None,
        }
    }
}
