//! The **newtype convention's desugaring** (`Types.ck`, TWO CONVENTIONS) — the
//! lowering of a `newtype`'s two synthetic surfaces, split out of
//! [`super::record_lower`] to hold that file under its R3 cap.
//!
//! A `newtype` value lowers to exactly its representation's words
//! (`plan_values_02.md` §4a). The two surfaces re-view those words across the
//! flat/frame representation boundary, GENERICALLY — keyed on the rep's
//! [`ValueRepr`] word list, never a `String` / `value` name:
//!
//! - the **rep read** `v.value` ([`Lowering::lower_rep_read`]) — materialize the
//!   receiver's FLAT newtype value into a rep-shaped frame the proven
//!   record-projection path (`s.value.len`) then loads out of by offset;
//! - the **construction** `N(r)` ([`Lowering::lower_newtype_ctor`]) — re-present
//!   the rep `r` in the newtype's OWN value representation: a zero-instruction
//!   identity retype when the two reprs agree (both base-pointer `Record`s), or
//!   the frame→flat bridge when the newtype has a distinct flat repr (a
//!   `String`'s two-word `Str`, the transitional residue retired by slice-8's
//!   Str→record collapse).
//!
//! [`Lowering::is_rep_read`] recognizes the read STRUCTURALLY — a
//! [`Ty::NamedTuple`]-typed access off a flat (non-`Record`) receiver — so no
//! per-type probe reaches codegen.

use std::sync::Arc;

use ck_hir::ExprId as HirExprId;
use ck_types::Ty;

use crate::floor_ir::{ExprId, ExprKind};
use crate::layout::{self, ValueRepr};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Whether `receiver.field` is the reserved rep read `v.value` — the
    /// construction twin's counterpart of the newtype convention. STRUCTURAL,
    /// name-free: the access's checked type is a [`Ty::NamedTuple`] (the rep N1
    /// registers) AND the receiver's checked type has a **flat** (non-`Record`)
    /// [`ValueRepr`] whose word count equals the rep's. A record-repr receiver
    /// (a base-pointer frame) is an ordinary named-tuple field projection and
    /// takes the record path; a scalar / `String` receiver has no field surface
    /// but the rep, so a `NamedTuple`-typed access off it is unambiguously the
    /// rep read.
    pub(super) fn is_rep_read(&self, hid: HirExprId, receiver: HirExprId) -> bool {
        let Some(result_ty @ Ty::NamedTuple(_)) = self.types.types.get(&hid) else {
            return false;
        };
        let Some(ValueRepr::Record(rep)) = layout::value_repr_of_ty(&self.builder, result_ty)
        else {
            return false;
        };
        let Some(recv_ty) = self.types.types.get(&receiver) else {
            return false;
        };
        match layout::value_repr_of_ty(&self.builder, recv_ty) {
            // A flat newtype value (a `String`'s `Str`, a scalar newtype's word)
            // whose word list matches the rep's — the rep-identity read.
            Some(recv_repr) if !matches!(recv_repr, ValueRepr::Record(_)) => {
                recv_repr.word_count() == ValueRepr::Record(rep).word_count()
            }
            _ => false,
        }
    }

    /// Lower the reserved rep read `v.value`: materialize the receiver's flat
    /// newtype value into a fresh rep-shaped frame (the ONE flat→frame bridge)
    /// and yield a reference to its base, typed as the rep [`Ty::NamedTuple`].
    /// The receiver's words ARE the rep's words (offset-0 full-width identity —
    /// a `String`'s `(position, len)` pair is exactly its rep tuple's two slots),
    /// so a single `Store` re-homes them into a frame the proven record-projection
    /// path (`s.value.len`) then loads out of by offset. Generic over the rep's
    /// `ValueRepr` word list; no `String` / `value` name appears.
    pub(super) fn lower_rep_read(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let result_ty = self.types.types.get(&hid).cloned();
        let Some(ValueRepr::Record(layout)) =
            result_ty.and_then(|t| layout::value_repr_of_ty(&self.builder, &t))
        else {
            return Err(LowerError::RecordLayout(span));
        };
        let value = self.lower_expr(receiver)?;
        // Frame integrity: the flat receiver must carry exactly the rep's words
        // (TY4c already typed the read; a mismatch here is a defensive honest
        // error, never a partially-populated frame).
        let repr = self
            .floor_repr(value)
            .ok_or(LowerError::RecordLayout(span))?;
        if repr.word_count() != ValueRepr::Record(Arc::clone(&layout)).word_count() {
            return Err(LowerError::RecordLayout(span));
        }
        let base = self.bind_frame_base(hid, layout.size, span);
        self.push_store(base, 0, value, span);
        self.record_locals.insert(base, layout);
        let id = self.local_ref(base, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower a `newtype` construction `N(r)` — the surface twin of the `v.value`
    /// rep read (`Types.ck`, TWO CONVENTIONS). The value already lowers to
    /// exactly its rep's words (`plan_values_02.md` §4a), so construction
    /// re-presents the rep `r` in the newtype's OWN value representation:
    ///
    /// - when the newtype's flat repr equals the rep's (both a base-pointer
    ///   `Record` — the general value-type newtype), a **zero-instruction
    ///   identity retype**: the newtype value IS the rep value;
    /// - when the newtype has a DISTINCT flat repr (a `String`'s two-word `Str`,
    ///   the transitional `ValueRepr::Str` residue retired by slice-8's Str→record
    ///   collapse, mirroring [`ret_flat_words`](crate::layout)), the frame→flat
    ///   bridge: materialize the rep into a frame and `Load` the newtype's native
    ///   flat words back out.
    ///
    /// Selection is on the two `ValueRepr` SHAPES, never a type name.
    pub(super) fn lower_newtype_ctor(
        &mut self,
        hid: HirExprId,
        args: &[HirExprId],
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let [arg] = args else {
            return Err(LowerError::RecordLayout(span));
        };
        let arg = *arg;
        let flat = self
            .types
            .types
            .get(&hid)
            .cloned()
            .and_then(|t| layout::value_repr_of_ty(&self.builder, &t));
        let rep = self
            .types
            .types
            .get(&arg)
            .cloned()
            .and_then(|t| layout::value_repr_of_ty(&self.builder, &t));
        let value = self.lower_expr(arg)?;
        match (flat, rep) {
            // Distinct flat repr over a base-pointer rep frame — bridge frame→flat.
            (Some(flat_repr), Some(ValueRepr::Record(layout)))
                if !matches!(flat_repr, ValueRepr::Record(_)) =>
            {
                let base = self.bind_frame_base(hid, layout.size, span);
                self.push_store(base, 0, value, span);
                let addr = self.local_ref(base, span);
                let id = self.builder.alloc(
                    ExprKind::Load {
                        addr,
                        offset: 0,
                        repr: flat_repr,
                    },
                    span,
                );
                self.record_type(id, hid);
                Ok(id)
            }
            // Same representation (both base-pointer records, or a shapeless rep) —
            // identity retype: the newtype value IS its rep value.
            _ => {
                self.record_type(value, hid);
                Ok(value)
            }
        }
    }
}
