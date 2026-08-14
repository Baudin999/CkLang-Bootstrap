//! The payload-variant tier's desugaring (LC5) — construction of a
//! **mixed-union** value as a tagged record, through the LC3 memory
//! primitives. No new layout primitive: variants ARE records (`data` is
//! sugar), so a payload variant composes from pieces that already exist.
//!
//! The repr rule is per-UNION, decided from the declaration and threaded down
//! by the driver ([`super::VariantFacts`]): an all-bare union keeps the P2.3
//! immediate tag word (nothing here fires); a union with ANY payload-carrying
//! variant is a **tagged record** — word 0 the tag, then the payload slots,
//! width = tag + max-of-cases (`arenas.md`). Both forms of a mixed-union value
//! desugar to a frame:
//!
//! - **construction** `Maybe::Some(42)` (a `Call` on a variant callee, typed
//!   by the `ck_types::variant_ctor` constructor synthesis) —
//!   `FrameAlloc(union size)` bound to a base local + a `Store` of the tag at
//!   offset 0 + one `Store` per payload at its slot;
//! - a **payload-free variant of a mixed union** in value position
//!   (`Maybe::None`) — the same frame with only the tag stored (unused payload
//!   slots; the repr is per-union, never per-variant).
//!
//! The value is the frame's base pointer — one word, exactly like an LC3
//! record — so it binds, merges through `match` block params, and matches
//! (the LC5 arm test loads the tag back at offset 0).
//!
//! **FC-b — the call boundary crosses BY VALUE, in codegen**: a mixed-union
//! value crossing a user-fn boundary is passed through here unchanged (its
//! one-word frame base). Its frame is a value-type POD — a tagged record —
//! so the codegen ABI flattens it to its word sequence at the caller and
//! repacks it into a fresh frame at the callee, the exact record word-list law
//! (`ck_codegen`'s `emit_call_arg` / `bind_params` / `ReturnMode::ValueWords`).
//! The callee owns its copy, never an alias; the arena-copy return path this
//! module once held is gone (FC-b). **Honest scope-outs remain**
//! ([`Lowering::reject_payload_value`]): a mixed-union value may not sit in an
//! effect-OP argument (`Assert::equal`, whose word compare would compare frame
//! pointers), a record field / list element (the one-word frame pointer would
//! alias), or an `==`/`!=` operand (`equals_struct` is a later stone). Each is
//! a spanned [`LowerError`], never a guessed layout.

use std::rc::Rc;

use ck_hir::{self as hir, ExprId as HirExprId, TypeId};
use ck_span::Span;

use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind};
use crate::lower::facts::VariantLayout;

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Lower a resolved value reference: a **payload-free variant of a mixed
    /// union** in value position (`Maybe::None`) desugars to its tagged-record
    /// frame ([`Self::lower_bare_mixed_variant`]); every other reference —
    /// including an all-bare union's variant, whose value stays the immediate
    /// P2.3 tag word — lowers 1:1 to the primitive `Ref`.
    pub(super) fn lower_ref_expr(
        &mut self,
        hid: HirExprId,
        res: hir::Resolution,
    ) -> Result<ExprId, LowerError> {
        if let hir::Resolution::Variant(vid) = res
            && self.variant_facts.is_mixed(vid)
        {
            return self.lower_bare_mixed_variant(hid, vid);
        }
        // A bare `let mut` local read is a `Ref` to the local's current backing
        // (a register value, no `Load`) — the register law (`mut_lower`; owner
        // ruling, 2026-07-18 option b).
        if let hir::Resolution::Local(local) = res
            && self.mut_locals.is_mut(local)
        {
            return Ok(self.lower_mut_local_read(hid, local));
        }
        // The coercion turbofish on a local (`a::<u8>`): the reference node was
        // checked at the target type while the local keeps its own — the `Ref`
        // (the source-repr word) rides the ONE `coerce` entry (`convert_lower`),
        // which folds a bare / same-repr reference to the 1:1 `Ref`.
        let span = self.hir.expr(hid).span;
        if let hir::Resolution::Local(local) = res {
            let from = self.types.locals.get(&local).cloned();
            let from_repr = from.as_ref().and_then(|t| self.leaf_repr_of_ty(t));
            let to = self.types.types.get(&hid).cloned();
            let inner = self.builder.alloc(ExprKind::Ref(res), span);
            let out = self.coerce(inner, from_repr, to, span);
            if out == inner {
                // 1:1 reference (bare / pure type change): the node carries
                // its checked type, like every other 1:1 lowering.
                self.record_type(inner, hid);
            } else if let Some(from) = from {
                // Wrapped: the inner `Ref` is the source-repr word; the outer
                // convert already carries the target type.
                self.builder.record_type(inner, from);
            }
            return Ok(out);
        }
        let id = self.builder.alloc(ExprKind::Ref(res), span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower a call expression: a `Call` whose callee is a **mixed-union
    /// variant** is a payload construction and desugars to its tagged-record
    /// frame ([`Self::lower_variant_ctor`]); every other call rejects
    /// mixed-union arguments (the LC5 ABI scope-out — the callee would receive
    /// a frame pointer) and lowers 1:1 to the primitive `Call`. A **generic**
    /// callee with a driver-minted stamp (LC6) retargets to the stamp
    /// ([`Self::lower_callee`]) — the call site targets the specialized copy,
    /// never the template.
    pub(super) fn lower_call_expr(
        &mut self,
        hid: HirExprId,
        callee: HirExprId,
        args: &[HirExprId],
    ) -> Result<ExprId, LowerError> {
        // The ambient `stop()` (owner, 2026-07-22): a call whose callee is a `Ref`
        // to a LOCAL is uniquely the `receive`-body `stop` binder — CkLang has no
        // first-class function values, so no other value-local is ever a callee.
        // It folds to the `Unit` dummy (`lower_local_call_noop`).
        if let hir::ExprKind::Ref(hir::Resolution::Local(_)) = self.hir.expr(callee).kind {
            return Ok(self.lower_local_call_noop(hid));
        }
        if let hir::ExprKind::Ref(hir::Resolution::Variant(vid)) = self.hir.expr(callee).kind
            && self.variant_facts.is_mixed(vid)
        {
            return self.lower_variant_ctor(hid, vid, args);
        }
        // A `newtype` construction `N(r)` (`Types.ck`, TWO CONVENTIONS) — a
        // `Call` whose callee is a **type** ref (the type stage synthesized its
        // constructor `Fn(rep) -> N`; a type name reaches call position only as a
        // constructor). Re-presents the rep `r` in the newtype's own value repr
        // (`record_lower::lower_newtype_ctor` — an identity retype, or the
        // `String` frame→flat bridge). Disjoint from the variant fork above:
        // a newtype callee is `Item(Type)`, a variant callee `Variant`.
        if let hir::ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Type(_))) =
            self.hir.expr(callee).kind
        {
            return self.lower_newtype_ctor(hid, args);
        }
        // FS-test: the armed test-floor special forms desugar whole at their
        // call sites ([`Self::lower_test_form`] — a test-cell word load/store).
        if let Some(desugared) = self.lower_special_form(hid, callee, args) {
            return desugared;
        }
        // LC10: `Panic::raise` desugars whole (`raise_lower`); a call to a
        // may-raise fn is legal only where the statement/tail hooks placed a
        // post-call check — anywhere else is an honest error.
        if let hir::ExprKind::Ref(hir::Resolution::Op(op)) = self.hir.expr(callee).kind
            && self.raise_facts.is_raise_op(op)
        {
            return self.lower_raise(hid, args);
        }
        if self.is_may_raise_call(hid) && self.checked_call_ok.take() != Some(hid) {
            return Err(LowerError::RaiseCallPosition(self.hir.expr(hid).span));
        }
        // FC-b: a mixed-union value crosses a USER-FN call boundary BY VALUE —
        // the pass passes it through unchanged (its one-word frame base) and the
        // codegen ABI flattens the frame's words at the caller / repacks them at
        // the callee (the record word-list law, `emit_call_arg` / `bind_params`),
        // so the callee owns its copy, never an alias. An effect-OP call
        // (`Ref(Op)` — `Assert::equal`, interface ops) keeps the honest
        // rejection: ops are not user fns and `equal` would word-compare the
        // frame pointer.
        let op_callee = match self.hir.expr(callee).kind {
            hir::ExprKind::Ref(hir::Resolution::Op(op)) => Some(op),
            _ => None,
        };
        let lowered_args = self.lower_call_args(hid, args, op_callee)?;
        let kind = ExprKind::Call {
            callee: self.lower_callee(callee)?,
            args: lowered_args,
        };
        let id = self.builder.alloc(kind, self.hir.expr(hid).span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// The armed special-form intercept — one gate, one table: FS-test's
    /// test-floor forms (`test_lower` — a test-cell word load/store).
    /// `Some(result)` when `callee` names a registered form; `None` for every
    /// ordinary call. Split from [`Self::lower_call_expr`] under the R4
    /// function-LoC cap, and kept as a gate (rather than inlined) because the
    /// actor-state slice that gives `Assert` a non-ambient channel replaces its
    /// one table wholesale. (The body dispatch does NOT: `Floor::call_indirect`
    /// is an ordinary floor leaf and never reaches this gate.)
    fn lower_special_form(
        &mut self,
        hid: HirExprId,
        callee: HirExprId,
        args: &[HirExprId],
    ) -> Option<Result<ExprId, LowerError>> {
        let hir::ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Fn(f))) =
            self.hir.expr(callee).kind
        else {
            return None;
        };
        let form = self.test_facts.form(f)?;
        Some(self.lower_test_form(hid, form, args))
    }

    /// Lower a call's arguments. Two marked rewrites from the sanctioned desugar
    /// synthesis channel (`lower::seats`), and everything else verbatim.
    ///
    /// **The release rewrite**: a RELEASE / receiver-base call (the region law)
    /// whose arg 0 is a marked local's base word — `c` IS the region (§3/§6) in
    /// `Actor::stop`'s munmap, and the drain's dispatch receiver is the
    /// instance's registry base — never the FE-placeholder the text carries.
    ///
    /// **The provider-cell insertion** (owner ruling #37(b)): an interface
    /// operation whose provider `fn` is an instance FORWARDER takes the
    /// CALLER's own receiver as its leading argument, so the receiver local the
    /// desugar marked for this body is threaded in ahead of the written
    /// arguments. Nothing ambient and no runtime search: the word is a local
    /// this body already holds, and the instance id inside the forwarder is a
    /// const seat off the roster.
    ///
    /// A body with NO marked receiver inserts nothing and lowers the call
    /// verbatim — because the refusal is the front end's, not this pass's. The
    /// call site is **E0508** on both the check and the emit path, from one
    /// decision (`ck_driver::dispatch::resolve_ops`) reading the SAME fact this
    /// pass reads: `Body::has_receiver`. So the arity-short call this leaves
    /// behind can never reach codegen — the two cannot disagree, because they
    /// are one condition.
    ///
    /// (The Supervisor registry base needs no rewrite of its own: it travels as
    /// an ordinary `sup` / `c.sup` value — no global cell.)
    fn lower_call_args(
        &mut self,
        hid: HirExprId,
        args: &[HirExprId],
        op_callee: Option<hir::OpId>,
    ) -> Result<Vec<ExprId>, LowerError> {
        let call_span = self.hir.expr(hid).span;
        let release_recv = self.seats.release(call_span);
        let mut lowered = Vec::with_capacity(args.len() + 1);
        if let Some(op) = op_callee
            && self.seats.needs_cell(op)
            && let Some(cell) = self.seats.cell()
        {
            lowered.push(self.local_ref(cell, call_span));
        }
        for (i, &arg) in args.iter().enumerate() {
            if op_callee.is_some() {
                self.reject_payload_value(arg)?;
            }
            if i == 0
                && let Some(recv) = release_recv
            {
                let span = self.hir.expr(arg).span;
                let base = self.local_ref(recv, span);
                self.record_type(base, arg);
                lowered.push(base);
                continue;
            }
            lowered.push(self.lower_expr(arg)?);
        }
        Ok(lowered)
    }

    /// Fold `stop()` — a call to a `receive`-body ambient value-local — to the
    /// `Unit` dummy (`0`), the same no-value shape `with mut` yields (owner,
    /// 2026-07-22). With no scheduler yet the actor is one-shot, so terminating
    /// it is a no-op that evaluates to `Unit`.
    fn lower_local_call_noop(&mut self, hid: HirExprId) -> ExprId {
        let dummy = self.int_const(0, self.hir.expr(hid).span);
        self.record_type(dummy, hid);
        dummy
    }

    /// Lower a call's callee: a generic callee the driver stamped (LC6 —
    /// keyed by the callee `Ref`'s span, the [`super::GenericStamps`]
    /// channel) becomes a `Ref` to the stamped copy's `FnId`; every other
    /// callee lowers through the ordinary expression walk.
    fn lower_callee(&mut self, callee: HirExprId) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(callee).span;
        let Some(stamped) = self.generic_stamps.lookup(span) else {
            return self.lower_expr(callee);
        };
        let id = self.builder.alloc(
            ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Fn(stamped))),
            span,
        );
        self.record_type(id, callee);
        Ok(id)
    }

    /// Desugar a payload-variant construction `Maybe::Some(42)` — a `Call`
    /// whose callee is a mixed-union variant — into its tagged-record frame:
    /// `FrameAlloc(union size)` + `Store` tag + per-payload `Store`s. Returns
    /// a reference to the frame's base local (the one-word union value),
    /// typed with the call's checked type (the parent union).
    pub(super) fn lower_variant_ctor(
        &mut self,
        hid: HirExprId,
        vid: TypeId,
        args: &[HirExprId],
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let (tag, layout) = self.mixed_variant_parts(vid, span)?;
        // TY6/E0701 already checked the arity; a mismatch here is defensive —
        // never a partially-stored frame.
        if args.len() != layout.slots.len() {
            return Err(LowerError::PayloadLayout(span));
        }
        let mut lowered = Vec::with_capacity(args.len());
        for &arg in args {
            self.reject_payload_value(arg)?;
            let value_span = self.hir.expr(arg).span;
            lowered.push((self.lower_expr(arg)?, value_span));
        }
        let base = self.bind_frame_base(hid, layout.union_size, span);
        self.store_tag(base, tag, span);
        for (slot, (value, value_span)) in layout.slots.iter().zip(&lowered) {
            // Frame integrity: the payload's word shape must match its slot's
            // (TY6/E0702 already rejected a mismatch on the checked paths).
            let repr = self
                .floor_repr(*value)
                .ok_or(LowerError::PayloadLayout(*value_span))?;
            if repr.word_count() != slot.repr.word_count() {
                return Err(LowerError::PayloadLayout(*value_span));
            }
            self.push_store(base, slot.offset, *value, *value_span);
        }
        let id = self.local_ref(base, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Desugar a **payload-free variant of a mixed union** in value position
    /// (`Maybe::None`): the per-union tagged-record repr with only the tag
    /// stored — the unused payload slots stay uninitialized (never read: the
    /// arm test compares the tag before any payload load).
    pub(super) fn lower_bare_mixed_variant(
        &mut self,
        hid: HirExprId,
        vid: TypeId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let (tag, layout) = self.mixed_variant_parts(vid, span)?;
        let base = self.bind_frame_base(hid, layout.union_size, span);
        self.store_tag(base, tag, span);
        let id = self.local_ref(base, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// A mixed-union variant's tag + layout, or the honest error: a mixed
    /// union marked inexpressible by the driver (a generic parent — LC6
    /// stamped generic fns, not generic union layouts — a
    /// named-payload variant, a payload outside the frame law) never lowers
    /// to a guessed frame.
    fn mixed_variant_parts(
        &self,
        vid: TypeId,
        span: Span,
    ) -> Result<(i64, Rc<VariantLayout>), LowerError> {
        let layout = self
            .variant_facts
            .layout(vid)
            .ok_or(LowerError::PayloadLayout(span))?;
        let tag = self
            .variant_facts
            .tag(vid)
            .ok_or(LowerError::MissingVariantTag(span))?;
        Ok((tag, layout))
    }

    /// Push `Store(Ref(base), 0, Const(tag))` — the union frame's tag word.
    fn store_tag(&mut self, base: hir::LocalId, tag: i64, span: Span) {
        let konst = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(tag)), span);
        self.push_store(base, 0, konst, span);
    }

    /// Whether the checker typed `hid` as a **mixed-union value** — the parent
    /// union (`Ty::Union` with a mixed-variant member) or a narrowed single
    /// variant of one. The LC5 honesty gate: such a value is a frame pointer,
    /// so positions that would silently alias or word-compare it are rejected.
    pub(super) fn is_mixed_union_typed(&self, hid: HirExprId) -> bool {
        match self.types.types.get(&hid) {
            Some(Ty::Union(members)) => members
                .iter()
                .any(|m| matches!(m, Ty::Nominal { id, .. } if self.variant_facts.is_mixed(*id))),
            Some(Ty::Nominal { id, .. }) => self.variant_facts.is_mixed(*id),
            _ => false,
        }
    }

    /// Reject a mixed-union value in a position that does not compose yet (a
    /// call argument, a record field, a list element, an `==` operand) — a
    /// real spanned [`LowerError::PayloadValue`], never a silently-aliased
    /// frame pointer.
    pub(super) fn reject_payload_value(&self, hid: HirExprId) -> Result<(), LowerError> {
        if self.is_mixed_union_typed(hid) {
            return Err(LowerError::PayloadValue(self.hir.expr(hid).span));
        }
        Ok(())
    }
}
