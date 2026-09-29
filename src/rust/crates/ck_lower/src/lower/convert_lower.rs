//! The **one value-level coercion entry** (`plan_values_02.md` §1.3–§1.5, "the
//! one architectural move"): [`Lowering::coerce`] carries an already-lowered
//! value into a *written* target type by wrapping it in a primitive-op-tier
//! [`ExprKind::ScalarConvert`] — codegen emits the single mechanical Cranelift
//! op (`ireduce` / `sextend` / `uextend` for the integer class, `fdemote` /
//! `fpromote` for the float class), **not** a floor leaf, so the ISA row-set is
//! unchanged. A same-**repr** pair is an identity: the entry folds it away and
//! returns the value untouched (f8/f16/f32 share the lowered `f32` repr — a
//! pure type change; only real footprint changes emit an op).
//!
//! Exactly **two surfaces** call it — the two places a target type is written
//! (§1a; the `fn` boundary is *not* a coercion site, in either direction):
//!
//! - the **coercion turbofish** `e::T` — a local reference (`a::<u8>`,
//!   `lower_ref_expr`) or a numeric literal (`21::<u8>`, `lower_lit`), whose
//!   node the checker typed at the target while the operand keeps its own
//!   type/width;
//! - the **`let` slot** `let x: T = e` (`lower_let_binder`) — the binder's
//!   type from `types.locals`, so `let m: u8 = n` over a runtime `n` is one
//!   `ireduce`. A value the checker KNOWS never reaches here unfitted:
//!   `let x: u8 = 258` is E0764 at check time (owner ruling 2026-09-29).
//!
//! The coercion is **type-directed** — source and target are checked types;
//! membership lives on the leaf repr (the settled `LeafReprs` snapshot), never
//! a `match type_name`. A cross float↔int pair has no machine op and no
//! checker producer, so it folds to identity here (the checker's class gate is
//! upstream); the op-selection half is [`ck_codegen`]'s `apply_scalar_convert`,
//! unchanged and already generic.

use ck_hir::{ExprId as HirExprId, LeafRepr};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ExprId, ExprKind};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Lower a general postfix coercion `value::Type` ([`ck_hir::ExprKind::Coerce`],
    /// `plan_values_02.md` §1b): lower the receiver, then ride the ONE
    /// [`Self::coerce`] entry with `from` = the value's checked repr and `to` =
    /// this node's checked target type. Every other coercion surface (the
    /// literal / local turbofish, the `let` slot) rides the same entry, so a
    /// scalar convert is a single instruction and a same-repr change is a no-op —
    /// no per-surface machinery.
    pub(super) fn lower_coerce(
        &mut self,
        hid: HirExprId,
        value: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let inner = self.lower_expr(value)?;
        let from = self
            .types
            .types
            .get(&value)
            .and_then(|t| self.leaf_repr_of_ty(t));
        let to = self.types.types.get(&hid).cloned();
        self.coerce(inner, from, to, span)
    }

    /// Coerce an already-lowered `value` from the `from` repr into the written
    /// target type `to` — the ONE entry every coercion surface rides. An
    /// integer value first passes the fit guard (`call_guard::guard_fit`): a
    /// value `to` does not hold raises `IntegerBound::Overflow`, so no
    /// conversion drops high bits or re-reads a sign (V5, ruling R22), the
    /// same-width `i64`↔`u64` pair included. Then returns `value` unchanged
    /// (identity fold) when either side is not a scalar leaf, the classes
    /// differ (no machine op exists — the checker gates upstream), or the
    /// machine footprints agree (a pure type change); otherwise wraps in a
    /// [`ExprKind::ScalarConvert`] recorded at the target type.
    pub(super) fn coerce(
        &mut self,
        value: ExprId,
        from: Option<LeafRepr>,
        to: Option<Ty>,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (Some(from), Some(to_ty)) = (from, to) else {
            return Ok(value);
        };
        let Some(to) = self.leaf_repr_of_ty(&to_ty) else {
            return Ok(value);
        };
        if from.float != to.float {
            return Ok(value);
        }
        let guarded = if from.float {
            value
        } else {
            self.guard_fit(value, from, to, span)?
        };
        if from.byte_width() == to.byte_width() {
            // A guarded read is a fresh node: it carries the target type.
            if guarded != value {
                self.builder.record_type(guarded, to_ty);
            }
            return Ok(guarded);
        }
        let value = guarded;
        let id = self
            .builder
            .alloc(ExprKind::ScalarConvert { from, to, value }, span);
        self.builder.record_type(id, to_ty);
        Ok(id)
    }

    /// The [`LeafRepr`] a checked type names, or `None` for a non-leaf type —
    /// read off the settled snapshot by `TypeId`, never a `match type_name`.
    pub(super) fn leaf_repr_of_ty(&self, ty: &Ty) -> Option<LeafRepr> {
        match ty {
            Ty::Nominal { id, args } if args.is_empty() => self.builder.leaf_reprs().get(*id),
            _ => None,
        }
    }
}
