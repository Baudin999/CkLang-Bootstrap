//! The list tier's **copy**: how a list comes to own its buffer (rulings R3
//! and R15, `redesign_lists.md`). A list stored into writable memory owns a
//! reservation of its own, and a whole list read back out of memory is copied
//! again, so a write shows through no binding that did not make it (Law 4).
//! What was just built needs no copy: a literal is laid straight into the
//! reservation it lands in.
//!
//! A copy is deep. When the element type owns buffers of its own (a list of
//! lists, a list of records holding lists) every element is copied by
//! `frame_copy::copy_value`, so the copy shares no buffer at any depth. Any
//! other element type moves as `len × stride` bytes, a word at a time when the
//! stride is whole words.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;

use crate::floor_ir::{ExprId, ExprKind, ScalarBinOp, Terminator};
use crate::layout::{ValueRepr, WORD_BYTES};

use super::list_lower::ListLayout;
use super::place::Place;
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// The list value `hid` as a buffer of its own: a literal is built fresh
    /// into a reservation of `layout`; any other value is copied into one.
    /// Every list stored into writable memory arrives through here, so no
    /// place shares a buffer with a value it did not build.
    pub(super) fn owned_list(
        &mut self,
        hid: HirExprId,
        layout: &ListLayout,
    ) -> Result<ExprId, LowerError> {
        if matches!(self.hir.expr(hid).kind, hir::ExprKind::List { .. }) {
            return self.lower_list_literal(hid, layout);
        }
        let span = self.hir.expr(hid).span;
        let source = self.list_source(hid)?;
        self.copy_list(&source, layout, span)
    }

    /// Where the descriptor of the list value `hid` sits, to be copied from: a
    /// place is copied where it lies, so a value read out of one pays one copy
    /// rather than two; any other value is bound into a frame first.
    pub(super) fn list_source(&mut self, hid: HirExprId) -> Result<Place, LowerError> {
        if let Some(place) = self.place_of(hid)? {
            return Ok(place);
        }
        let span = self.hir.expr(hid).span;
        let value = self.lower_expr(hid)?;
        self.spill_list(value, span)
    }

    /// A fresh copy of the list whose descriptor sits at `source`, into a new
    /// reservation of `layout`, its length with it.
    pub(super) fn copy_list(
        &mut self,
        source: &Place,
        layout: &ListLayout,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let buffer = self.reserve_list(layout, span)?;
        let len = self.copy_elements(source, buffer, layout, span)?;
        let position = self.local_ref(buffer, span);
        let len = self.len_ref(len, span);
        self.list_value((position, len), &layout.ty, span)
    }

    /// Copy the live elements of the list at `source` into the buffer `dst`
    /// and answer the bound length they were counted by.
    pub(super) fn copy_elements(
        &mut self,
        source: &Place,
        dst: LocalId,
        layout: &ListLayout,
        span: Span,
    ) -> Result<LocalId, LowerError> {
        let len = self.descriptor_len(source, span)?;
        let len = self.bind_temp(len, span);
        let position = self.descriptor_position(source, span)?;
        let src = self.bind_temp(position, span);
        let capacity = u64::from(layout.capacity(span)?);
        if self.owns_buffers(&layout.elem) {
            let (stride, elem) = (layout.stride, layout.elem.clone());
            self.counted_loop(len, capacity, span, |this, i| {
                let from = this.strided(src, i, stride, span);
                let to = this.strided(dst, i, stride, span);
                let at = |base| Place {
                    base,
                    offset: 0,
                    ty: elem.clone(),
                };
                this.copy_value(&at(from), &at(to), span)
            })?;
            return Ok(len);
        }
        let (unit, repr) = if layout.stride.is_multiple_of(WORD_BYTES) {
            (WORD_BYTES, ValueRepr::Int)
        } else {
            (1, ValueRepr::Byte)
        };
        let per_element = layout.stride / unit;
        let factor = self.len_const(per_element, span)?;
        let count = self.len_ref(len, span);
        let units = self.len_op(ScalarBinOp::Mul, count, factor, span)?;
        let units = self.bind_temp(units, span);
        let most = capacity.saturating_mul(u64::from(per_element));
        self.counted_loop(units, most, span, |this, k| {
            let from = this.strided(src, k, unit, span);
            let from = this.local_ref(from, span);
            let word = this.builder.alloc(
                ExprKind::Load {
                    addr: from,
                    offset: 0,
                    repr: repr.clone(),
                },
                span,
            );
            let to = this.strided(dst, k, unit, span);
            this.push_store(to, 0, word, span);
            Ok(())
        })?;
        Ok(len)
    }

    /// Run `body(k)` for every `k` in `0..count`, as a loop in the CFG:
    /// `head(k): k < count ? body : exit`. `most` is the most times the body
    /// can run, so an arena reservation inside it is priced that many times
    /// (the loop-sizing rule, `loop_lower`). Nothing a user bound changes
    /// inside, so no `let mut` word threads through the head; `k` is the one
    /// `usize` counter.
    fn counted_loop(
        &mut self,
        count: LocalId,
        most: u64,
        span: Span,
        mut body: impl FnMut(&mut Self, LocalId) -> Result<(), LowerError>,
    ) -> Result<(), LowerError> {
        let head = self.builder.create_block(span);
        let body_block = self.builder.create_block(span);
        let exit = self.builder.create_block(span);
        let k = self.fresh_local();
        self.builder.add_param(head, k);
        self.local_words.insert(k, 1);
        let zero = self.len_const(0, span)?;
        self.builder.terminate(
            self.current,
            Terminator::Jump {
                block: head,
                args: vec![zero],
            },
        );
        self.current = head;
        let (a, b) = (self.len_ref(k, span), self.len_ref(count, span));
        let more = self.len_op(ScalarBinOp::Lt, a, b, span)?;
        self.builder.terminate(
            head,
            Terminator::Branch {
                cond: more,
                then_block: body_block,
                else_block: exit,
            },
        );
        self.current = body_block;
        let outer = self.loop_factor;
        self.loop_factor = outer.saturating_mul(most);
        body(self, k)?;
        self.loop_factor = outer;
        let one = self.len_const(1, span)?;
        let step = self.len_ref(k, span);
        let next = self.len_op(ScalarBinOp::Add, step, one, span)?;
        self.builder.terminate(
            self.current,
            Terminator::Jump {
                block: head,
                args: vec![next],
            },
        );
        self.current = exit;
        Ok(())
    }
}
