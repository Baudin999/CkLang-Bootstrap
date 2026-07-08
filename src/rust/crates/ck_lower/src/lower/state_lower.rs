//! The actor-state desugaring (`MA3c-2a`) — the pass-side half of
//! [`super::state_facts`] (see its docs for the region law and how each body
//! kind reaches the region base).
//!
//! Both forms are compositions of primitives that already exist — the
//! FS5-Arena arena-cell [`ExprKind::CellBase`] read and the LC3 [`ExprKind::Load`] /
//! [`ExprKind::Store`] word ops — so **codegen is untouched** and the floor
//! ISA stays pinned:
//!
//! - a bare state-field READ (`count`) → `Load(region + offset)`, typed with
//!   the field's checked (declared) type;
//! - a state-field WRITE (`count with mut count + 1`) → evaluate the value,
//!   `Store(region + offset, value)` pushed as an effect statement, and a
//!   folded dummy as the expression's `Unit` "value" (the
//!   [`super::supervisor_lower`] effect-form precedent — `with mut` mutates,
//!   it does not produce a value).
//!
//! A `with mut` whose target is NOT an armed state field is the honest
//! spanned [`LowerError::WithMutTarget`] — `let mut` / `Buffer` targets are
//! later slices, never a guessed store.

use ck_hir::{self as hir, ExprId as HirExprId};
use ck_span::Span;

use crate::arena_cell;
use crate::floor_ir::{ExprId, ExprKind, StmtKind};
use crate::layout::ValueRepr;

use super::state_facts::StateRegion;
use super::{LowerError, Lowering};

impl Lowering<'_> {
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

    /// Lower `target with mut value`: an armed state-field target stores the
    /// evaluated value at the field's offset (an effect statement) and yields
    /// a folded dummy as the `Unit` value; any other target is the honest
    /// [`LowerError::WithMutTarget`].
    pub(super) fn lower_with_mut(
        &mut self,
        hid: HirExprId,
        target: HirExprId,
        value: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let Some(offset) = self.state_field_offset(target) else {
            return Err(LowerError::WithMutTarget(self.hir.expr(target).span));
        };
        // A mixed-union value would alias its frame pointer into persistent
        // state — the LC5 ABI scope-out, an honest error (state fields are
        // one word this slice anyway; MA4's codec widens them).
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
