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
//! Every other `let mut` value is **one frame store** (`redesign_lists.md`
//! V1): it lives at an address the binder owns, and every mutation writes that
//! memory, never re-points the local. A record rides the frame its
//! construction built, or a copy of the record another binding holds —
//! `record.field with mut …`, `record with mut { … }` and the whole-value
//! `record with mut <expr>` all store into that frame through its place
//! (`mut_frame::assign_place`, `frame_copy`). A list, a union, a tuple and every other
//! wide value rides a frame of its own (`mut_frame`): a list's length is word
//! 1 of its descriptor there (ruling R2), and a whole value read out of it is
//! a copy (ruling R3). Nothing but a one-word `Int` rides a register.
//! (An actor-scope `let mut` is a field of the §2a-desugared actor record —
//! `plan_actor_state.md` §2a — so no actor-special state path exists here.)

use std::collections::BTreeMap;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{BlockId, ExprId, LetBinding, StmtKind};
use crate::layout::{ValueRepr, value_repr_of_ty};

use super::{LowerError, Lowering};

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
    /// Bind `let mut user = value`: a one-word `Int` by the register law —
    /// lower + §1.3-coerce the initializer into the binder's written type (the
    /// one coercion the immutable binder runs), bind it to a fresh backing
    /// local, and record the declaration; a declared record into the frame
    /// its construction builds; every other value into a frame of its own
    /// (`mut_frame`). Judged on the BINDER's checked type.
    pub(super) fn lower_let_mut_binder(
        &mut self,
        user: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        let to = self
            .types
            .locals
            .get(&user)
            .cloned()
            .ok_or(LowerError::MutLocalShape(span))?;
        match value_repr_of_ty(&self.builder, &to) {
            // The generic `let mut` RECORD local (owner, 2026-07-21: the actor
            // `state` block IS a `let mut state: State` record): a declared
            // record binds the frame the record machinery builds (LC3,
            // `record_lower`), and `state.f with mut …` / `state with mut { … }`
            // store over that same frame in place.
            Some(ValueRepr::Record(row)) if row.by_ref() => {
                self.lower_let_mut_record(user, value, span)
            }
            Some(ValueRepr::Int) => {
                let value_id = self.lower_mut_init(value, Some(to), span)?;
                let cur = self.push_mut_value(value_id, span);
                self.mut_locals.declare(user, cur);
                Ok(())
            }
            Some(_) => self.lower_let_mut_frame(user, value, &to, span),
            None => Err(LowerError::MutLocalShape(span)),
        }
    }

    /// Bind a `let mut` record local to a frame it owns, registered so field
    /// stores land in it: the frame a construction builds, or a copy of a
    /// record another binding holds. Binding that other frame itself would let
    /// a store through this local change a binding that never mutated (Law 4).
    fn lower_let_mut_record(
        &mut self,
        user: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        let (base, layout) = if self.is_fresh_frame(value) {
            self.lower_record_like(value)?
        } else {
            let (source, frame) = self.frame_source(value)?;
            (self.copied_frame(&source, &frame, span)?, frame)
        };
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
        Ok(())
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

    /// Lower `target with mut value` — the one mutation operator
    /// (`docs/syntax.md` · "Mutation: `with` and `with mut`"), aimed at a
    /// place. A register `let mut` rebinds by the register law
    /// ([`Self::rebind_mut_local`]); an index path stores one element
    /// (`list_slot`); a record local is written over its own frame; every
    /// other place path — a `let mut` frame, a field, an element, actor state
    /// — takes the value at the place (`mut_frame`). Anything that names no
    /// place is the honest [`LowerError::WithMutTarget`].
    pub(super) fn lower_with_mut(
        &mut self,
        hid: HirExprId,
        target: HirExprId,
        value: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        match self.hir.expr(target).kind {
            hir::ExprKind::Ref(hir::Resolution::Local(local)) if self.mut_locals.is_mut(local) => {
                return self.rebind_mut_local(hid, local, value, span);
            }
            hir::ExprKind::Index { receiver, index } => {
                return self.store_list_element(hid, receiver, index, value);
            }
            _ => {}
        }
        let Some(place) = self.place_of(target)? else {
            return Err(LowerError::WithMutTarget(self.hir.expr(target).span));
        };
        self.assign_place(&place, value)?;
        Ok(self.unit_dummy(hid, span))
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
    pub(super) fn lower_mut_init(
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
