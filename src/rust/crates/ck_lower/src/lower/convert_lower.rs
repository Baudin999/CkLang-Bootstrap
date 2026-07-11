//! Scalar **repr-conversion** lowering (A4) — the value-turbofish `expr::<T>`
//! surface (`plan_values.md` §3a/§10 A4). When the checker types a local
//! reference as a float tag that differs from the local's declared tag
//! (`i::<f32>` pinning an `f64` local to `f32`), the reference lowers to a
//! primitive-op-tier [`ExprKind::ScalarConvert`] — codegen emits the single
//! mechanical Cranelift op (`fdemote` / `fpromote` for the float class), **not**
//! a floor leaf, so the ISA row-set is unchanged. A same-**repr** pin is an
//! identity: the pass folds it away (the bare `Ref` lowers 1:1), so a
//! `ScalarConvert` only ever carries tags whose machine reprs differ (f8/f16/f32
//! share the lowered `f32` repr, A4b — an f8↔f16↔f32 pin is a pure type change;
//! only f8/f16/f32↔f64 emit an op).
//!
//! The conversion is **type-directed** — the source tag is the local's checked
//! type, the target the reference's checked type; membership lives on the leaf
//! repr (the settled `LeafReprs` snapshot), never a `match type_name`. B1
//! rides the **same** `ScalarConvert` node for the
//! integer tier: an int local pinned to a different int width (`a::<u8>`,
//! `b::<Int>`) lowers to a `ScalarConvert` whose codegen is a single
//! `sextend`/`uextend`/`ireduce` — zero new nodes. A cross float↔int pin has no
//! producer and stays out of the node (kept unchanged by the checker).

use ck_hir::{self as hir, ExprId as HirExprId, LeafRepr, LocalId};
use ck_types::Ty;

use crate::floor_ir::{ExprId, ExprKind};

use super::Lowering;

impl Lowering<'_> {
    /// The `(source, target)` scalar tags of a local reference that carries a
    /// **real machine** repr conversion — the local's checked tag and the
    /// reference node's checked tag, when both are floats and their **reprs**
    /// differ. A same-**repr** pin (f8↔f16↔f32, all the lowered `f32` repr, or a
    /// literal same-width pin) is a pure type change with no machine op, so it
    /// folds to identity here (`None`) and the caller lowers the bare `Ref` 1:1
    /// (A4b, `plan_values.md` §3a). `None` also covers a non-float local, an
    /// unpinned reference, or an untyped node.
    pub(super) fn scalar_conversion_tags(
        &self,
        hid: HirExprId,
        local: LocalId,
    ) -> Option<(LeafRepr, LeafRepr)> {
        let from = self.leaf_repr_of_ty(self.types.locals.get(&local)?)?;
        let to = self.leaf_repr_of_ty(self.types.types.get(&hid)?)?;
        // A conversion stays within a class — float→float (A4) or int→int (B1);
        // a cross float↔int pin has no producer, so it is not a `ScalarConvert`
        // (the checker keeps such a pin's local type unchanged upstream).
        if from.float != to.float {
            return None;
        }
        // Repr footprint differs ⟺ a real machine op is needed
        // (`fdemote`/`fpromote` for a float, `sextend`/`uextend`/`ireduce` for
        // an int); a same-repr pin (incl. a same-width signedness-only change)
        // is identity — folded away here so the bare `Ref` lowers 1:1.
        (from.byte_width() != to.byte_width()).then_some((from, to))
    }

    /// Lower a repr-converting local reference (`i::<f32>`): wrap the plain
    /// `Ref` — the source-repr word — in a [`ExprKind::ScalarConvert`] carrying
    /// the source and target tags. The inner `Ref` is recorded with the
    /// local's (source) type; the outer node inherits the reference's checked
    /// (target) type.
    pub(super) fn lower_scalar_convert(
        &mut self,
        hid: HirExprId,
        res: hir::Resolution,
        tags: (LeafRepr, LeafRepr),
    ) -> ExprId {
        let (from, to) = tags;
        let span = self.hir.expr(hid).span;
        let inner = self.builder.alloc(ExprKind::Ref(res), span);
        if let hir::Resolution::Local(local) = res
            && let Some(ty) = self.types.locals.get(&local)
        {
            self.builder.record_type(inner, ty.clone());
        }
        let id = self.builder.alloc(
            ExprKind::ScalarConvert {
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

impl Lowering<'_> {
    /// The [`LeafRepr`] a checked type names, or `None` for a non-leaf type —
    /// read off the settled snapshot by `TypeId`, never a `match type_name`.
    fn leaf_repr_of_ty(&self, ty: &Ty) -> Option<LeafRepr> {
        match ty {
            Ty::Nominal { id, args } if args.is_empty() => self.builder.leaf_reprs().get(*id),
            _ => None,
        }
    }
}
