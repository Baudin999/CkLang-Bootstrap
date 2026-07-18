//! The **actor state-field store law** (`MA3c-2a`): a bare `state`-field read
//! lowers to a word `Load` off the actor's state region and `field with mut
//! value` to the matching `Store` — the persistent, observable mutable state
//! lives in MEMORY, and mutation stays a **visible store** (that is the point).
//!
//! Both are compositions of primitives that already exist — the FS5-Arena
//! arena-cell [`ExprKind::CellBase`] read and the LC3 [`ExprKind::Load`] /
//! [`ExprKind::Store`] word ops — so **codegen is untouched** and the floor ISA
//! stays pinned:
//!
//! - a bare READ (`count`) → `Load(region + offset)`, typed with the field's
//!   checked (declared) type;
//! - a WRITE (`count with mut count + 1`) → evaluate the value, `Store(region +
//!   offset, value)` pushed as an effect statement, and a folded dummy as the
//!   expression's `Unit` "value" (the [`super::supervisor_lower`] effect-form
//!   precedent — `with mut` mutates, it does not produce a value).
//!
//! A **`let mut` local is NOT here**: since the owner's option-b ruling
//! (2026-07-18) a scalar `let mut` is a REGISTER value threaded through
//! block params ([`super::mut_lower`], the register law), never a store — only
//! actor `state`, the persistent observable state, keeps the store law. The
//! `with mut` dispatch ([`super::mut_lower::Lowering::lower_with_mut`]) routes a
//! state-field target here and a `let mut` local to the register law.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;

use crate::arena_cell;
use crate::floor_ir::{ExprId, ExprKind, StmtKind};
use crate::layout::ValueRepr;

use super::state_facts::StateRegion;
use super::{LowerError, Lowering};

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
    /// Route one `let` statement: a `let mut` single binder takes the register
    /// law's bind ([`Self::lower_let_mut_binder`] — `mut_lower`); every other
    /// shape keeps the immutable path (`record_lower::lower_let_stmt`).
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

    /// Lower `field with mut value` by the store law: the evaluated value is
    /// `Store`d at the state region's `offset` as an effect statement and the
    /// expression yields a folded dummy `Unit` (`with mut` mutates, it does not
    /// produce a value). The `let mut` local case rebinds by the register law
    /// instead (`mut_lower`); this is the state-field arm of that dispatch.
    pub(super) fn lower_state_field_store(
        &mut self,
        hid: HirExprId,
        value: HirExprId,
        offset: u32,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        // A mixed-union value would alias its frame pointer through the field —
        // the LC5 ABI scope-out, an honest error (state fields are one word this
        // slice anyway; MA4's codec widens them).
        self.reject_payload_value(value)?;
        let value_id = self.lower_expr(value)?;
        let addr = self.state_region_addr(span)?;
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
