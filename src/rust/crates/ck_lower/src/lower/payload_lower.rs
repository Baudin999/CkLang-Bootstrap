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
//! **`MA2a` — the call-boundary COPY**: a mixed-union value crosses a user-fn
//! call boundary by copy (arg = a fresh caller-side frame copy the callee
//! owns; return = a copy into the ARENA — the caller-outliving space String
//! results already ride). **Honest ABI scope-outs remain**
//! ([`Lowering::reject_payload_value`]): a
//! mixed-union value may not yet cross a call boundary (an argument — which
//! also covers `Assert::equal`, whose word compare would silently compare
//! frame pointers), sit in a record field / list element (the one-word frame
//! pointer would alias, not copy), or be compared with `==`/`!=`
//! (`equals_struct` is a later stone). Each is a spanned [`LowerError`], never
//! a guessed layout. Passing/returning payload unions lands with the
//! MetaEvent/FS6 work.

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
        // MA3c-2a: a bare state-field read in an armed actor body desugars to
        // a word `Load` off the actor's state region (`state_lower`).
        if let hir::Resolution::Local(local) = res
            && let Some(offset) = self.state_facts.offset_of(local)
        {
            return self.lower_state_field_read(hid, offset);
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
        if let hir::ExprKind::Ref(hir::Resolution::Variant(vid)) = self.hir.expr(callee).kind
            && self.variant_facts.is_mixed(vid)
        {
            return self.lower_variant_ctor(hid, vid, args);
        }
        // The armed special forms desugar whole at their call sites
        // ([`Self::lower_special_form`] — supervisor / test-floor / the
        // MA3c-2b kernel cycle).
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
        // MA2a: a mixed-union value crosses a USER-FN call boundary BY COPY
        // (send-is-serialize's semantic precursor — the callee owns its
        // copy, never an alias of the caller's frame). An effect-OP call
        // (`Ref(Op)` — `Assert::equal`, interface ops) keeps the honest
        // rejection: ops are not user fns and `equal` would word-compare
        // the frame pointer.
        let op_callee = matches!(
            self.hir.expr(callee).kind,
            hir::ExprKind::Ref(hir::Resolution::Op(_))
        );
        let mut lowered_args = Vec::with_capacity(args.len());
        for &arg in args {
            if op_callee {
                self.reject_payload_value(arg)?;
            }
            let value = self.lower_expr(arg)?;
            lowered_args.push(match self.union_width_of(arg) {
                Some(width) if !op_callee => self.copy_union_frame(arg, value, width),
                _ => value,
            });
        }
        let kind = ExprKind::Call {
            callee: self.lower_callee(callee)?,
            args: lowered_args,
        };
        let id = self.builder.alloc(kind, self.hir.expr(hid).span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// The armed special-form intercepts, one gate for the three tables:
    /// `FS7a`'s `Supervisor` forms (`supervisor_lower` — `CallIndirect` /
    /// arena-cell store), FS-test's test-floor forms (`test_lower` —
    /// byte-copy loop / `StrPair` split / test-cell word), and the `MA3c-2b`
    /// kernel cycle (`scheduler_lower` — the ONE sanctioned unbounded
    /// back-edge). `Some(result)` when `callee` names a registered form;
    /// `None` for every ordinary call. Split from [`Self::lower_call_expr`]
    /// under the R4 function-LoC cap.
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
        if let Some(form) = self.supervisor_facts.form(f) {
            return Some(self.lower_supervisor_form(hid, form, args));
        }
        if let Some(form) = self.test_facts.form(f) {
            return Some(self.lower_test_form(hid, form, args));
        }
        if let Some(step) = self.scheduler_facts.cycle_step(f) {
            return Some(self.lower_scheduler_cycle(hid, step, args));
        }
        None
    }

    /// The union frame width of a mixed-union-typed expression, if it is one
    /// — every variant of a mixed union carries the same `union_size`, so any
    /// member's layout answers for the whole union (`MA2a`).
    pub(super) fn union_width_of(&self, hid: HirExprId) -> Option<u32> {
        match self.types.types.get(&hid)? {
            Ty::Union(members) => members.iter().find_map(|m| match m {
                Ty::Nominal { id, .. } => Some(self.variant_facts.layout(*id)?.union_size),
                _ => None,
            }),
            Ty::Nominal { id, .. } => Some(self.variant_facts.layout(*id)?.union_size),
            _ => None,
        }
    }

    /// Copy a mixed-union value's tagged-record frame word-for-word into a
    /// fresh frame and return a reference to the copy's base — the `MA2a` call
    /// crossing: the callee (or the caller, for a return riding the arena)
    /// owns the copy, never an alias (the `with`-update copy shape, LC3).
    pub(super) fn copy_union_frame(&mut self, hid: HirExprId, value: ExprId, width: u32) -> ExprId {
        let span = self.hir.expr(hid).span;
        let src = self.bind_scalar(value, span);
        let dst = self.bind_frame_base(hid, width, span);
        self.copy_union_words(src, dst, width, span);
        self.local_ref(dst, span)
    }

    /// The `MA2a` RETURN crossing: when the body's checked return type is a
    /// mixed union, copy the returned frame into an ARENA allocation and
    /// return the arena base instead — the callee's own frame dies at
    /// return, and the arena is the caller-outliving space (the String
    /// concat-result precedent; same lifetime, same footprint pricing, same
    /// boundary-checked OOM). Any other return value passes through
    /// untouched.
    pub(super) fn lower_union_return(
        &mut self,
        root: HirExprId,
        value: ExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let is_union_ret = matches!(
            &self.body_ty,
            Some(Ty::Union(members))
                if members.iter().any(
                    |m| matches!(m, Ty::Nominal { id, .. } if self.variant_facts.is_mixed(*id)))
        ) || matches!(
            &self.body_ty,
            Some(Ty::Nominal { id, .. }) if self.variant_facts.is_mixed(*id)
        );
        if !is_union_ret {
            return Ok(value);
        }
        let Some(width) = self.union_width_of(root) else {
            return Err(LowerError::PayloadLayout(span));
        };
        let src = self.bind_scalar(value, span);
        let size = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(i64::from(width))), span);
        let dst = self.arena_alloc_local(root, size, span)?;
        self.copy_union_words(src, dst, width, span);
        Ok(self.local_ref(dst, span))
    }

    /// The word-for-word union frame copy: `width / 8` word `Load`/`Store`
    /// pairs at ascending offsets (union frames are word-granular — a
    /// two-word `String` payload slot copies as two plain words,
    /// bit-identically).
    pub(super) fn copy_union_words(
        &mut self,
        src: hir::LocalId,
        dst: hir::LocalId,
        width: u32,
        span: Span,
    ) {
        for k in 0..(width / 8) {
            let addr = self.local_ref(src, span);
            let load = self.builder.alloc(
                ExprKind::Load {
                    addr,
                    offset: k * 8,
                    repr: crate::layout::ValueRepr::Int,
                },
                span,
            );
            self.push_store(dst, k * 8, load, span);
        }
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
