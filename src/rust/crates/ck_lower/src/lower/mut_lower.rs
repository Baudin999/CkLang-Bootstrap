//! The **register law** for scalar `let mut` locals (owner ruling, 2026-07-18,
//! "option b"): a `let mut` local lowers as a **register value threaded through
//! block params**, never a memory slot. This is a TOTAL, unconditional law, not
//! an optimization — CkLang has no address-of, no pointers to locals, and no
//! reference captures, so a scalar `let mut` provably never escapes; "always a
//! threaded register value" is therefore exactly as deterministic and manifest
//! as "always a store". It supersedes the store-law slot code (a `FrameAlloc`
//! stack slot with per-mutation `Load`/`Store`), which cost ~12% on the primes
//! drag race's loop-carried RMW store chain on P-cores.
//!
//! The mechanism is SSA over the pass's own bookkeeping, NOT Cranelift
//! `Variable`/`declare_var` machinery (CONDEMNED by the same ruling — the
//! threading decision lives in the PASS, codegen stays dumb):
//!
//! - each in-scope `let mut` local names a **current backing local** (a
//!   synthetic [`LocalId`]); a bare read is a `Ref` to it (no `Load`), and a
//!   `with mut` rebinds it to a fresh backing local (no `Store`, SSA);
//! - across a loop back-edge every in-scope mutable local threads through the
//!   loop HEAD as a block param, seeded by the entry jump and updated on the
//!   back-edge (`loop_lower`, the counter's block-param shape generalized to a
//!   vector) — UNCONDITIONALLY, every in-scope local, never analyzed for actual
//!   mutation (conditional threading is the condemned heuristic);
//! - across a `match` merge every in-scope mutable local threads through the
//!   merge block params the same way the match's value param does
//!   (`match_lower`), again unconditionally.
//!
//! A value read AFTER a loop rides the head param out through the exit: the
//! loop's exit block is reached only from the head's condition-false branch, so
//! the head dominates it and its param value is live there — no exit param and
//! no `Branch`-carried arg needed (`Branch` carries none by design).
//!
//! A **`let mut` RECORD** local rides a frame, not a register (a record is a
//! sized value, not a word): the binder allocates the frame (the ordinary
//! record ctor), a field read is the record projection `Load`, and
//! `record.field with mut …` / `record with mut { … }` store over the field's
//! slot IN PLACE — no copy. The actor `state { … }` block IS such a `let mut
//! state: State` record (owner, 2026-07-21): the driver-settled [`StateBlock`]
//! desugars bare field reads to `state.field` and `count with mut …` to that
//! in-place store — pure record + `let mut`, no ambient cell, no state region.
//! Only body-local `let mut` scalars ride registers.

use std::collections::BTreeMap;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId, Symbol};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{BlockId, ExprId, LetBinding, StmtKind};
use crate::layout::{FieldSlot, ValueRepr, value_repr_of_ty};

use super::{LowerError, Lowering};

/// The actor-`state` block, desugared to a `let mut state: State` record (owner,
/// 2026-07-21). The driver settles it per slot body: the state record's frame
/// [`RecordLayout`], each field's const-folded default (in layout-field order),
/// and the bare state-field local of this body (the resolver's item-scope local
/// referenced as `count`) paired with its field name. The pass builds the frame
/// once at the body's entry and threads the field-local map, so `count` reads
/// `state.count` and `count with mut …` stores in place — pure record + `let
/// mut`, no ambient cell.
pub struct StateBlock {
    /// The state record's frame layout (field name → slot).
    pub layout: std::sync::Arc<crate::layout::RecordLayout>,
    /// Each field's const-folded default value, parallel to `layout.fields`.
    pub defaults: Vec<crate::floor_ir::ConstVal>,
    /// Each bare state-field local of THIS body, paired with its field name.
    pub field_locals: Vec<(LocalId, Symbol)>,
}

/// The register law's `let mut` bookkeeping: each in-scope mutable local's value
/// (the synthetic backing local a read references) plus the lexical scope stack
/// that drops a local from scope when its declaring block ends.
#[derive(Default)]
pub(super) struct MutLocals {
    /// Each in-scope `let mut` local → its current backing local. Sorted by
    /// `LocalId` (a `BTreeMap`), so the deterministic iteration order fixes how
    /// carried locals thread through loop heads and match merges — the total
    /// law needs a stable order, never a `HashMap`'s.
    current: BTreeMap<LocalId, LocalId>,
    /// The lexical scope stack: the `let mut` locals DECLARED in each open
    /// block, dropped from [`Self::current`] when the block's scope pops. A mut
    /// local declared inside a loop body / match arm exists only there.
    scopes: Vec<Vec<LocalId>>,
}

impl MutLocals {
    /// Enter a lexical block scope (`lower_scope_block`).
    pub(super) fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    /// Leave the innermost lexical block scope, dropping the `let mut` locals it
    /// declared — they are out of scope past the block.
    pub(super) fn pop_scope(&mut self) {
        if let Some(frame) = self.scopes.pop() {
            for local in frame {
                self.current.remove(&local);
            }
        }
    }

    /// Record a fresh `let mut` DECLARATION: `user`'s current value is `cur`, in
    /// scope until this block pops.
    fn declare(&mut self, user: LocalId, cur: LocalId) {
        self.current.insert(user, cur);
        if let Some(frame) = self.scopes.last_mut() {
            frame.push(user);
        }
    }

    /// Repoint `user` at a new backing local `cur` — a `with mut` rebind or a
    /// control-flow re-seed. The scope it lives in is unchanged.
    fn rebind(&mut self, user: LocalId, cur: LocalId) {
        self.current.insert(user, cur);
    }

    /// Whether `user` is an in-scope `let mut` local (the read/rebind guard).
    pub(super) fn is_mut(&self, user: LocalId) -> bool {
        self.current.contains_key(&user)
    }

    /// `user`'s current backing local (`is_mut` guards every caller).
    pub(super) fn backing(&self, user: LocalId) -> LocalId {
        self.current[&user]
    }

    /// The in-scope `let mut` locals, in the deterministic threading order.
    pub(super) fn in_scope(&self) -> Vec<LocalId> {
        self.current.keys().copied().collect()
    }

    /// Snapshot the current backings of `users` (parallel), for restoring each
    /// `match` arm to the pre-match state before it lowers.
    pub(super) fn snapshot(&self, users: &[LocalId]) -> Vec<LocalId> {
        users.iter().map(|u| self.current[u]).collect()
    }

    /// Restore `users` to a `backings` snapshot (parallel vectors).
    pub(super) fn restore(&mut self, users: &[LocalId], backings: &[LocalId]) {
        for (&u, &b) in users.iter().zip(backings) {
            self.current.insert(u, b);
        }
    }
}

/// The `let mut` locals a loop carries across its back-edge (the register law's
/// total rule): every in-scope mutable local threads through the loop HEAD as a
/// block param — the counter's shape, generalized to a vector.
pub(super) struct LoopCarry {
    /// The carried user locals, in deterministic order (parallel to `params`).
    users: Vec<LocalId>,
    /// The head block param each carried local threads through.
    params: Vec<LocalId>,
}

impl Lowering<'_> {
    /// Bind `let mut user = value` by the register law: lower + §1.3-coerce the
    /// initializer into the binder's written type (the same one coercion the
    /// immutable binder runs), bind it to a fresh backing local, and record the
    /// declaration. One `Int` word this slice (a block param is one typed word),
    /// judged on the BINDER's checked type — a wider/narrower binder is the
    /// honest [`LowerError::MutLocalShape`], checked before anything lowers.
    pub(super) fn lower_let_mut_binder(
        &mut self,
        user: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        let to = self.types.locals.get(&user).cloned();
        // The generic `let mut` RECORD local (owner, 2026-07-21: the actor
        // `state` block IS a `let mut state: State` record). A record-typed
        // binder — or a record-like initializer — binds a frame the record
        // machinery already builds (LC3, `record_lower`); it is registered as a
        // mutable record local so `state.f with mut …` / `state with mut { … }`
        // store over the same frame in place. There is no actor-special path:
        // this is the ONE record + `let mut` law, judged on the value shape.
        let is_record = matches!(
            to.as_ref().map(|ty| value_repr_of_ty(&self.builder, ty)),
            Some(Some(ValueRepr::Record(_)))
        );
        if is_record || self.hir_record_like(value) {
            let (base, layout) = self.lower_record_like(value)?;
            let base_ref = self.local_ref(base, span);
            self.record_type(base_ref, value);
            self.push_stmt(
                StmtKind::Let {
                    binding: LetBinding::Simple(Some(user)),
                    value: base_ref,
                },
                span,
            );
            self.record_locals.insert(user, layout);
            self.local_words.insert(user, 1);
            self.mut_records.insert(user);
            return Ok(());
        }
        let ok = to
            .as_ref()
            .is_some_and(|ty| value_repr_of_ty(&self.builder, ty) == Some(ValueRepr::Int));
        if !ok {
            return Err(LowerError::MutLocalShape(span));
        }
        let value_id = self.lower_mut_init(value, to, span)?;
        let cur = self.push_mut_value(value_id, span);
        self.mut_locals.declare(user, cur);
        Ok(())
    }

    /// Whether `local` is a **`let mut` record** local — a record value mutated
    /// in place (the [`Lowering::mut_records`] set). Guards the record arms of
    /// [`Self::lower_with_mut`].
    pub(super) fn is_mut_record(&self, local: LocalId) -> bool {
        self.mut_records.contains(&local)
    }

    /// The `(state record base, field slot)` a bare state-field local resolves
    /// to, or `None` if `local` is not a state field of this slot body (the
    /// actor-`state` desugar). A hit means `count` reads `state.count` and
    /// `count with mut …` stores over that slot in place.
    pub(super) fn state_field_slot(&self, local: LocalId) -> Option<(LocalId, FieldSlot)> {
        let base = self.state_base?;
        let name = *self.state_fields.get(&local)?;
        let slot = self.record_locals.get(&base)?.field(name).cloned()?;
        Some((base, slot))
    }

    /// Register `local` as a mutable record local over `layout` (the actor
    /// `state` desugar's entry: a synthesized state frame that field reads /
    /// `with mut` writes route through, exactly as a `let mut` record binder).
    pub(super) fn declare_mut_record(
        &mut self,
        local: LocalId,
        layout: std::sync::Arc<crate::layout::RecordLayout>,
    ) {
        self.record_locals.insert(local, layout);
        self.local_words.insert(local, 1);
        self.mut_records.insert(local);
    }

    /// Materialize the actor-`state` block as a `let mut state: State` record at
    /// the body's entry (owner, 2026-07-21): a [`ExprKind::FrameAlloc`] of the
    /// state record's size, one [`ExprKind::Store`] per field seeding its
    /// const-folded default, registered as a mutable record local. The
    /// field-local map is recorded so bare reads / `with mut` writes route to
    /// this frame's slots. Nothing here is actor-special — it is the ordinary
    /// record ctor + `let mut` record law, driven by driver-settled facts.
    pub(super) fn build_state_block(&mut self, sb: &StateBlock, span: Span) {
        // A fresh base local bound to the state record's `FrameAlloc` — untyped
        // (no source HIR id); the arena-footprint walk reads the size off the
        // field stores below, so an untyped alloc here is honest.
        let alloc = self.builder.alloc(
            crate::floor_ir::ExprKind::FrameAlloc {
                size: sb.layout.size,
            },
            span,
        );
        let base = self.fresh_local();
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(base)),
                value: alloc,
            },
            span,
        );
        self.local_words.insert(base, 1);
        for (slot, default) in sb.layout.fields.iter().zip(&sb.defaults) {
            let value = self
                .builder
                .alloc(crate::floor_ir::ExprKind::Const(default.clone()), span);
            self.push_store(base, slot.offset, value, span);
        }
        self.declare_mut_record(base, std::sync::Arc::clone(&sb.layout));
        self.state_base = Some(base);
        for &(local, name) in &sb.field_locals {
            self.state_fields.insert(local, name);
        }
    }

    /// A bare `let mut` read: a fresh `Ref` to the current backing local, typed
    /// with the read's checked type — no `Load`, the value rides a register.
    pub(super) fn lower_mut_local_read(&mut self, hid: HirExprId, user: LocalId) -> ExprId {
        let span = self.hir.expr(hid).span;
        let cur = self.mut_locals.backing(user);
        let id = self.local_ref(cur, span);
        self.record_type(id, hid);
        id
    }

    /// Lower `target with mut value`: a `let mut` local rebinds by the register
    /// law ([`Self::rebind_mut_local`]); anything else is the honest
    /// [`LowerError::WithMutTarget`].
    pub(super) fn lower_with_mut(
        &mut self,
        hid: HirExprId,
        target: HirExprId,
        value: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = self.hir.expr(target).kind
            && self.mut_locals.is_mut(local)
        {
            return self.rebind_mut_local(hid, local, value, span);
        }
        // A bare state-field local (`count with mut count + m`): the actor-state
        // desugar maps the field-local to its slot in the `let mut state`
        // record, so this stores over that slot in place — the same in-place
        // store a `state.count with mut …` produces.
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = self.hir.expr(target).kind
            && let Some((base, slot)) = self.state_field_slot(local)
        {
            return self.store_record_field(hid, base, slot.offset, value, span);
        }
        // `record.field with mut e` over a `let mut` record local: an in-place
        // store over that field's slot in the same frame (no copy).
        if let hir::ExprKind::FieldAccess {
            receiver,
            field_name,
        } = self.hir.expr(target).kind
            && let hir::ExprKind::Ref(hir::Resolution::Local(local)) = self.hir.expr(receiver).kind
            && self.is_mut_record(local)
        {
            let layout = std::sync::Arc::clone(&self.record_locals[&local]);
            let slot = layout
                .field(field_name)
                .ok_or(LowerError::WithMutTarget(self.hir.expr(target).span))?;
            let offset = slot.offset;
            return self.store_record_field(hid, local, offset, value, span);
        }
        // `record with mut { f: e, … }` over a `let mut` record local: store
        // each override field over its slot in the same frame in place.
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = self.hir.expr(target).kind
            && self.is_mut_record(local)
        {
            return self.store_record_overrides(hid, local, value, span);
        }
        Err(LowerError::WithMutTarget(self.hir.expr(target).span))
    }

    /// Store `value` over `slot` in the mutable record frame based at `base` —
    /// the shared in-place field update (`record.field with mut …` and the
    /// actor-state field desugar both land here). Yields the folded `Unit`
    /// dummy (`with mut` mutates, it produces no value).
    fn store_record_field(
        &mut self,
        hid: HirExprId,
        base: LocalId,
        offset: u32,
        value: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        self.reject_payload_value(value)?;
        // The value was checked to match the field's declared type; lowering it
        // yields the word(s) the slot holds (`None` → the identity coercion).
        let value_id = self.lower_mut_init(value, None, span)?;
        self.push_store(base, offset, value_id, span);
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Store each override field of a headless brace over its slot in the
    /// mutable record frame based at `local`, in place (`record with mut { … }`).
    fn store_record_overrides(
        &mut self,
        hid: HirExprId,
        local: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let layout = std::sync::Arc::clone(&self.record_locals[&local]);
        // The override brace borrows the HIR arena (`'a`), not `&self`, so the
        // per-field lowering below may take `&mut self` freely (as
        // `lower_with_update` does).
        let overrides: Vec<(Symbol, HirExprId, Span)> =
            super::record_lower::headless_brace(self.hir, value)
                .ok_or(LowerError::WithMutTarget(self.hir.expr(value).span))?
                .iter()
                .map(|f| (f.name, f.value, f.name_span))
                .collect();
        for (name, field_value, name_span) in overrides {
            self.reject_payload_value(field_value)?;
            let slot = layout
                .field(name)
                .cloned()
                .ok_or(LowerError::UnknownField(name_span))?;
            let value_id = self.lower_mut_init(field_value, None, span)?;
            self.push_store(local, slot.offset, value_id, span);
        }
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Rebind a `let mut` local by the register law: evaluate + coerce the value
    /// into the binder's type, bind it to a fresh backing local, and repoint the
    /// local — no store. The expression yields the folded `Unit` dummy (`with
    /// mut` mutates, it does not produce a value).
    fn rebind_mut_local(
        &mut self,
        hid: HirExprId,
        user: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        self.reject_payload_value(value)?;
        let to = self.types.locals.get(&user).cloned();
        let value_id = self.lower_mut_init(value, to, span)?;
        let cur = self.push_mut_value(value_id, span);
        self.mut_locals.rebind(user, cur);
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Lower + §1.3-coerce a `let mut` / `with mut` initializer into the
    /// binder's written type — the ONE `coerce` entry the immutable binder runs.
    fn lower_mut_init(
        &mut self,
        value: HirExprId,
        to: Option<Ty>,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let raw = self.lower_expr(value)?;
        let from = self
            .builder
            .type_of(raw)
            .and_then(|t| self.leaf_repr_of_ty(t));
        Ok(self.coerce(raw, from, to, span))
    }

    /// Bind `value_id` to a fresh synthetic backing local (SSA: each rebind gets
    /// its own, so a read is a plain `Ref`), track it as one word, and return
    /// it.
    fn push_mut_value(&mut self, value_id: ExprId, span: Span) -> LocalId {
        let cur = self.fresh_local();
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(cur)),
                value: value_id,
            },
            span,
        );
        self.local_words.insert(cur, 1);
        cur
    }

    /// Open a loop's carry: create one HEAD block param per in-scope `let mut`
    /// local (appended AFTER the loop's own counter param) and return the carry.
    /// The caller seeds the entry jump with [`Self::carry_refs`] BEFORE
    /// [`Self::point_carry_to_params`] repoints the locals at the new params.
    pub(super) fn open_loop_carry(&mut self, head: BlockId) -> LoopCarry {
        let users = self.mut_locals.in_scope();
        let mut params = Vec::with_capacity(users.len());
        for _ in &users {
            let p = self.fresh_local();
            self.builder.add_param(head, p);
            self.local_words.insert(p, 1);
            params.push(p);
        }
        LoopCarry { users, params }
    }

    /// A carry's jump args: a fresh `Ref` to each carried local's CURRENT
    /// backing, in the carry's order — the entry seed (pre-loop backings) and
    /// the back-edge (post-body backings) both call this against the live map.
    pub(super) fn carry_refs(&mut self, carry: &LoopCarry, span: Span) -> Vec<ExprId> {
        carry
            .users
            .iter()
            .map(|&u| {
                let cur = self.mut_locals.backing(u);
                self.local_ref(cur, span)
            })
            .collect()
    }

    /// Repoint every carried local at its head param — done before the loop body
    /// (so the condition + body read the param) and again after the loop (so the
    /// exit reads the param that rode the condition-false edge out).
    pub(super) fn point_carry_to_params(&mut self, carry: &LoopCarry) {
        for (&u, &p) in carry.users.iter().zip(&carry.params) {
            self.mut_locals.rebind(u, p);
        }
    }
}
