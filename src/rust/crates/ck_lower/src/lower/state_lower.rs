//! The **`let` dispatch** (`MA3c-2a` residue): route a `let mut` single binder
//! to the register law ([`super::mut_lower`]) and every other `let` shape to
//! the immutable path. Since the owner's option-b ruling (2026-07-18) a scalar
//! `let mut` is a REGISTER value threaded through block params, never a store.
//!
//! The actor `state`-field store law that once lived here (a bare `state`-field
//! read → `Load(region + offset)`, `field with mut value` → the matching
//! `Store`) was deleted with the driver actor back-end; it is re-expressed in
//! CkLang over ordinary `state` reads/writes by a later slice.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;

use super::{LowerError, Lowering};

/// The single [`LocalId`] a `let mut` pattern binds, when it is a bare binder
/// (`let mut x`) or a type-asserted one (`let mut x: Int`) — the two
/// irrefutable forms a mutable local takes this slice (the checker's
/// `mut_binder_local` twin). Any other shape declares no mutable binding and
/// keeps the immutable `let` path (a mutable destructure is a later slice).
fn mut_binder_local(pattern: &hir::Pattern) -> Option<LocalId> {
    match pattern.kind {
        hir::PatternKind::Binder(local) => Some(local),
        hir::PatternKind::TypeAssert { binder } => binder,
        _ => None,
    }
}

impl Lowering<'_> {
    /// Route one `let` statement: a `let mut` single binder takes the register
    /// law's bind ([`Self::lower_let_mut_binder`] — `mut_lower`); every other
    /// shape keeps the immutable path (`record_lower::lower_let_stmt`).
    pub(super) fn lower_let_dispatch(
        &mut self,
        pattern: &hir::Pattern,
        value: HirExprId,
        mutable: bool,
        span: Span,
    ) -> Result<(), LowerError> {
        match mutable.then(|| mut_binder_local(pattern)).flatten() {
            Some(local) => self.lower_let_mut_binder(local, value, span),
            None => self.lower_let_stmt(pattern, value, span),
        }
    }
}
