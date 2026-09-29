//! The **frame primitives** — the three nodes every memory-backed value is
//! built from, and the only place the pass constructs them.
//!
//! A value that does not fit a register lives at an ADDRESS: a record frame
//! (LC3), a payload union's tagged frame (LC5), a list's element buffer (LC4),
//! a `let mut` value's own frame (`mut_frame`). Every one of them is the same three
//! moves — bind a base, take a reference to it, write words at an offset from
//! it — so they live together here rather than in whichever tier happened to
//! need them first (they were `record_lower`'s tail; nothing about them is
//! record-shaped, and `list_slot`, `payload_lower`, `mut_lower` and
//! `state_lower` all reach for them).
//!
//! [`Lowering::push_store`] and [`Lowering::push_store_at`] are ONE store with
//! two ways to aim it: a frame-base local, or an address expression an
//! [`ExprKind::Offset`] already computed. There is one [`ExprKind::Store`] node
//! and one law over both.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;

use ck_types::Ty;

use crate::floor_ir::{ExprId, ExprKind, StmtKind};

use super::Lowering;

impl Lowering<'_> {
    /// Bind a fresh synthetic base local to a [`ExprKind::FrameAlloc`] of
    /// `size` bytes, spanned at the construct it desugars from and typed with
    /// its checked type (the arena-footprint walk reads the type; an untyped
    /// body's frame is honestly reported as an untyped allocation). Shared
    /// with the LC5 payload-union construction (`payload_lower` — a mixed
    /// union is a tagged record, the same frame).
    pub(super) fn bind_frame_base(&mut self, hid: HirExprId, size: u32, span: Span) -> LocalId {
        let alloc = self.builder.alloc(ExprKind::FrameAlloc { size }, span);
        self.record_type(alloc, hid);
        self.bind_scalar(alloc, span)
    }

    /// [`Self::bind_frame_base`] for a frame the pass reserves for a value of
    /// the type `ty` rather than for a source construct — a `let mut` value's
    /// own frame (`mut_frame`), a list's spilled descriptor (`list_lower`).
    pub(super) fn bind_frame(&mut self, size: u32, ty: &Ty, span: Span) -> LocalId {
        let alloc = self.builder.alloc(ExprKind::FrameAlloc { size }, span);
        self.builder.record_type(alloc, ty.clone());
        self.bind_scalar(alloc, span)
    }

    /// Push `Store(Ref(base), offset, value)` as an effect statement.
    pub(super) fn push_store(&mut self, base: LocalId, offset: u32, value: ExprId, span: Span) {
        let addr = self.local_ref(base, span);
        self.push_store_at(addr, offset, value, span);
    }

    /// Push `Store(addr, offset, value)` as an effect statement over an already
    /// computed ADDRESS expression — the same one store, aimed by an
    /// [`ExprKind::Offset`] rather than by a frame-base local (`xs[i] with mut
    /// …`, `list_slot`).
    pub(super) fn push_store_at(&mut self, addr: ExprId, offset: u32, value: ExprId, span: Span) {
        let store = self.builder.alloc(
            ExprKind::Store {
                addr,
                offset,
                value,
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(store), span);
    }

    /// A fresh `Ref` node to `local`, spanned `span` (each use site gets its
    /// own node — codegen emits per node, so an address is never re-created).
    pub(super) fn local_ref(&mut self, local: LocalId, span: Span) -> ExprId {
        self.builder
            .alloc(ExprKind::Ref(hir::Resolution::Local(local)), span)
    }
}
