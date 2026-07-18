//! The **one store law** over the two mutable target families: the actor-state
//! desugaring (`MA3c-2a`) and the `let mut` fixed-slot locals (the owner
//! ruling, 2026-07-18 — `plan.md` · "let-mut loop-carried locals").
//!
//! Both families are compositions of primitives that already exist — the
//! FS5-Arena arena-cell [`ExprKind::CellBase`] read, the LC3
//! [`ExprKind::FrameAlloc`] frame slot, and the LC3 [`ExprKind::Load`] /
//! [`ExprKind::Store`] word ops — so **codegen is untouched** and the floor
//! ISA stays pinned:
//!
//! - a bare READ (`count` / a `let mut` local `i`) → `Load(base + offset)`,
//!   typed with the binder's checked type;
//! - a WRITE (`count with mut count + 1` / `i with mut i + 1`) → evaluate the
//!   value, `Store(base + offset, value)` pushed as an effect statement, and a
//!   folded dummy as the expression's `Unit` "value" (the
//!   [`super::supervisor_lower`] effect-form precedent — `with mut` mutates,
//!   it does not produce a value).
//!
//! The two families differ only in where `base + offset` points ([`MutTarget`]):
//! a state field addresses the actor's persistent state region at the field's
//! driver-settled offset ([`super::state_facts`] — see its docs for the region
//! law); a `let mut` local addresses its own **fixed one-word frame slot**
//! (a [`ExprKind::FrameAlloc`], i.e. a Cranelift stack slot) at offset 0. A
//! mutable binding is FIXED MEMORY and mutation stays a **visible store** —
//! that is the point (copy-vs-mutate cost stays in the source, never an
//! optimizer's choice). Register-SSA / block-param threading of user locals is
//! CONDEMNED by the same ruling — the lowering decision lives here, in the
//! pass; codegen chooses nothing.
//!
//! A `with mut` whose target is NOT in either family is the honest spanned
//! [`LowerError::WithMutTarget`] — `Buffer` builders and field paths are
//! later slices, never a guessed store.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;

use crate::arena_cell;
use crate::floor_ir::{ExprId, ExprKind, StmtKind};
use crate::layout::{ValueRepr, WORD_BYTES};

use super::state_facts::StateRegion;
use super::{LowerError, Lowering};

/// The two mutable target families a `with mut` may store into — the ONE
/// target family of the store law (owner ruling, 2026-07-18).
enum MutTarget {
    /// An armed actor state field: the field's byte offset into the actor's
    /// state region.
    State(u32),
    /// A `let mut` local: the synthetic base local holding its fixed frame
    /// slot's address.
    Slot(LocalId),
}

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
    /// Route one `let` statement: a `let mut` single binder takes the
    /// fixed-slot bind ([`Self::lower_let_mut_binder`] — the store law);
    /// every other shape keeps the immutable path
    /// (`record_lower::lower_let_stmt`).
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

    /// The state-field byte offset of `hid` when it is a bare reference to an
    /// armed state-field local, else `None` — the read/write hook's guard.
    pub(super) fn state_field_offset(&self, hid: HirExprId) -> Option<u32> {
        match self.hir.expr(hid).kind {
            hir::ExprKind::Ref(hir::Resolution::Local(local)) => self.state_facts.offset_of(local),
            _ => None,
        }
    }

    /// The slot-base local of `local` when it is a `let mut` binder bound
    /// earlier in this body, else `None` — the mut-local read hook's guard
    /// (the [`Self::state_field_offset`] twin, keyed by resolved local).
    pub(super) fn mut_slot(&self, local: LocalId) -> Option<LocalId> {
        self.mut_slots.get(&local).copied()
    }

    /// Resolve `hid` to the mutable target family it names, else `None`:
    /// a bare reference to an armed state field or to a `let mut` local.
    fn mut_target_of(&self, hid: HirExprId) -> Option<MutTarget> {
        if let Some(offset) = self.state_field_offset(hid) {
            return Some(MutTarget::State(offset));
        }
        match self.hir.expr(hid).kind {
            hir::ExprKind::Ref(hir::Resolution::Local(local)) => {
                self.mut_slot(local).map(MutTarget::Slot)
            }
            _ => None,
        }
    }

    /// Materialize the state-region base address for this body: a `spawn`
    /// body loads the current-arena cell (the alloc-retarget's exact read —
    /// `Supervisor::run` adopted the region before dispatching the behavior);
    /// a hoisted `receive` handler references its `state_region` ABI word.
    /// Only called under an armed table (the hooks guard on
    /// [`Self::state_field_offset`]).
    fn state_region_addr(&mut self, span: Span) -> Result<ExprId, LowerError> {
        match self.state_facts.region() {
            Some(StateRegion::Cell) => {
                let slot = self
                    .builder
                    .cell_base(arena_cell::SYMBOL, arena_cell::SIZE, span);
                Ok(self.builder.alloc(
                    ExprKind::Load {
                        addr: slot,
                        offset: 0,
                        repr: ValueRepr::Int,
                    },
                    span,
                ))
            }
            Some(StateRegion::Local(local)) => Ok(self.local_ref(local, span)),
            // Defensive: the hooks only fire on an armed table.
            None => Err(LowerError::WithMutTarget(span)),
        }
    }

    /// Bind `let mut local = value` by the store law: the binding is FIXED
    /// MEMORY — a one-word frame slot ([`ExprKind::FrameAlloc`], a Cranelift
    /// stack slot) bound to a synthetic base local, the initializer coerced
    /// into the binder's written type (§1.3, the same one coercion the
    /// immutable path runs) and `Store`d into word 0. Every later read `Load`s
    /// the slot ([`Self::lower_mut_local_read`]) and every `with mut` `Store`s
    /// it ([`Self::lower_with_mut`]) — so the value survives loop back-edges
    /// and match merges in memory, no register threading. One `Int` word this
    /// slice (the state-field width law), judged on the BINDER's checked type
    /// (§1.3: the slot has the written type, whatever the initializer's node
    /// shape): a wider or narrower binder is the honest
    /// [`LowerError::MutLocalShape`], checked before anything lowers.
    fn lower_let_mut_binder(
        &mut self,
        local: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        let to = self.types.locals.get(&local).cloned();
        let slot_ok = to.as_ref().is_some_and(|ty| {
            crate::layout::value_repr_of_ty(&self.builder, ty) == Some(ValueRepr::Int)
        });
        if !slot_ok {
            return Err(LowerError::MutLocalShape(span));
        }
        let raw = self.lower_expr(value)?;
        let from = self
            .builder
            .type_of(raw)
            .and_then(|t| self.leaf_repr_of_ty(t));
        let value_id = self.coerce(raw, from, to, span);
        let base = self.bind_frame_base(value, WORD_BYTES, span);
        self.push_store(base, 0, value_id, span);
        self.mut_slots.insert(local, base);
        Ok(())
    }

    /// Lower a bare state-field read: `Load(region + offset)`, typed with the
    /// field's checked (declared) type.
    pub(super) fn lower_state_field_read(
        &mut self,
        hid: HirExprId,
        offset: u32,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let addr = self.state_region_addr(span)?;
        let load = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset,
                repr: ValueRepr::Int,
            },
            span,
        );
        self.record_type(load, hid);
        Ok(load)
    }

    /// Lower a bare `let mut` local read: `Load(slot, 0)`, typed with the
    /// binder's checked type — [`Self::lower_state_field_read`]'s twin over
    /// the local's fixed frame slot.
    pub(super) fn lower_mut_local_read(&mut self, hid: HirExprId, base: LocalId) -> ExprId {
        let span = self.hir.expr(hid).span;
        let addr = self.local_ref(base, span);
        let load = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: 0,
                repr: ValueRepr::Int,
            },
            span,
        );
        self.record_type(load, hid);
        load
    }

    /// Lower `target with mut value` — the ONE store law over both mutable
    /// target families ([`MutTarget`]): the evaluated value is `Store`d at the
    /// target's base + offset as an effect statement and the expression yields
    /// a folded dummy `Unit` (`with mut` mutates, it does not produce a
    /// value). Any other target is the honest [`LowerError::WithMutTarget`].
    pub(super) fn lower_with_mut(
        &mut self,
        hid: HirExprId,
        target: HirExprId,
        value: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let Some(mut_target) = self.mut_target_of(target) else {
            return Err(LowerError::WithMutTarget(self.hir.expr(target).span));
        };
        // A mixed-union value would alias its frame pointer through the slot —
        // the LC5 ABI scope-out, an honest error (mutable slots are one word
        // this slice anyway; MA4's codec widens them).
        self.reject_payload_value(value)?;
        let value_id = self.lower_expr(value)?;
        let (addr, offset) = match mut_target {
            MutTarget::State(offset) => (self.state_region_addr(span)?, offset),
            MutTarget::Slot(base) => (self.local_ref(base, span), 0),
        };
        let store = self.builder.alloc(
            ExprKind::Store {
                addr,
                offset,
                value: value_id,
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(store), span);
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }
}
