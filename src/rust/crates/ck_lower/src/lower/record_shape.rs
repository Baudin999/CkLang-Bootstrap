//! Free HIR-shape helpers for the record tier ([`super::record_lower`]) —
//! pure classifiers over a body arena, kept out of the `impl Lowering` file so
//! they borrow the body (not `&self`) and stay under the R3 file-LoC cap.

use ck_hir::{self as hir, ExprId as HirExprId};

use crate::floor_ir::LetBinding;

/// The field initializers of a headless record brace (`{ f: v }`, the right
/// operand of a `with`-override), or `None` for any other shape. A free
/// function over the HIR body so the returned slice borrows the body arena,
/// not `&self`.
pub(super) fn headless_brace(hir: &hir::Body, hid: HirExprId) -> Option<&[hir::FieldInit]> {
    match &hir.expr(hid).kind {
        hir::ExprKind::Record { ty: None, fields } => Some(fields),
        _ => None,
    }
}

/// Reduce a list-shaped `let` pattern to a [`LetBinding::RestList`] iff it is
/// the one irrefutable list pattern — a single `[..rest]` capturing element
/// (E0731); anything else drops to `Simple(None)`.
pub(super) fn rest_binding(elements: &[hir::Pattern]) -> LetBinding {
    if let [only] = elements
        && let hir::PatternKind::Rest {
            binder: Some(local),
        } = only.kind
    {
        return LetBinding::RestList(local);
    }
    LetBinding::Simple(None)
}
