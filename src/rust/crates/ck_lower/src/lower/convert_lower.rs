//! Float **width-conversion** lowering (A4) — the value-turbofish `expr::<T>`
//! surface (`plan_values.md` §3a/§10 A4). When the checker types a local
//! reference as a float width that differs from the local's declared width
//! (`i::<f32>` pinning an `f64` local to `f32`), the reference lowers to a
//! primitive-op-tier [`ExprKind::FloatConvert`] — codegen emits a single native
//! Cranelift `fdemote` / `fpromote`, **not** a floor leaf, so the ISA row-set
//! is unchanged. A same-**repr** pin is an identity: the pass folds it away (the
//! bare `Ref` lowers 1:1), so a `FloatConvert` only ever carries widths whose
//! machine reprs differ (f8/f16/f32 share the lowered `f32` repr, A4b — an
//! f8↔f16↔f32 pin is a pure type change; only f8/f16/f32↔f64 emit an op).
//!
//! The conversion is **type-directed** — the source width is the local's
//! checked type, the target the reference's checked type; membership lives on
//! the type ([`ck_types::Primitive::is_float`]), never a `match type_name`.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_types::Ty;

use crate::floor_ir::{ExprId, ExprKind};
use crate::layout::FloatWidth;

use super::Lowering;

impl Lowering<'_> {
    /// The `(source, target)` float widths of a local reference that carries a
    /// **real machine** width conversion — the local's checked width and the
    /// reference node's checked width, when both are floats and their **reprs**
    /// differ. A same-**repr** pin (f8↔f16↔f32, all the lowered `f32` repr, or a
    /// literal same-width pin) is a pure type change with no machine op, so it
    /// folds to identity here (`None`) and the caller lowers the bare `Ref` 1:1
    /// (A4b, `plan_values.md` §3a). `None` also covers a non-float local, an
    /// unpinned reference, or an untyped node.
    pub(super) fn float_conversion_widths(
        &self,
        hid: HirExprId,
        local: LocalId,
    ) -> Option<(FloatWidth, FloatWidth)> {
        let from = float_width_of(self.types.locals.get(&local)?)?;
        let to = float_width_of(self.types.types.get(&hid)?)?;
        // Repr footprint differs ⟺ a real `fdemote`/`fpromote` is needed; same
        // repr (incl. same width) is identity — folded away.
        (from.byte_width() != to.byte_width()).then_some((from, to))
    }

    /// Lower a float-converting local reference (`i::<f32>`): wrap the plain
    /// `Ref` — the source-width word — in a [`ExprKind::FloatConvert`] carrying
    /// the source and target widths. The inner `Ref` is recorded with the
    /// local's (source) type; the outer node inherits the reference's checked
    /// (target-width) type.
    pub(super) fn lower_float_convert(
        &mut self,
        hid: HirExprId,
        res: hir::Resolution,
        widths: (FloatWidth, FloatWidth),
    ) -> ExprId {
        let (from, to) = widths;
        let span = self.hir.expr(hid).span;
        let inner = self.builder.alloc(ExprKind::Ref(res), span);
        if let hir::Resolution::Local(local) = res
            && let Some(ty) = self.types.locals.get(&local)
        {
            self.builder.record_type(inner, ty.clone());
        }
        let id = self.builder.alloc(
            ExprKind::FloatConvert {
                from,
                to,
                value: inner,
            },
            span,
        );
        self.record_type(id, hid);
        id
    }
}

/// The [`FloatWidth`] a checked type names, or `None` for a non-float type —
/// the one map from the float type family to its frame width.
fn float_width_of(ty: &Ty) -> Option<FloatWidth> {
    match ty {
        Ty::Primitive(p) => FloatWidth::from_primitive(*p),
        _ => None,
    }
}
