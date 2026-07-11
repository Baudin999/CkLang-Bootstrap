//! The String-`+` desugaring (LC4) — concatenation through Floor-core
//! primitives, replacing the deleted `ck_codegen/src/concat.rs` (the flagged
//! `stdlib_is_the_interface` anti-pattern: `+` composed in Rust codegen).
//!
//! A **String-typed** `+` (per the LC1 side-table — synthesis-only, never an
//! operand-shape guess) lowers to:
//!
//! 1. split each operand's two-word `(ptr, len)` value into scalar locals
//!    ([`LetBinding::StrPair`]);
//! 2. `total = len_l + len_r` (a primitive `ScalarOp`);
//! 3. `dst = Alloc(total)` — the one arena allocation, typed `String` so the
//!    arena-footprint walk sizes it exactly as it sized the old `BinaryOp`
//!    node (the 16-byte handle + honestly-unbounded content);
//! 4. two **CFG byte-copy loops** (`Offset`/`Load`/`Store` over
//!    [`ValueRepr::Byte`], a `Branch`/`Jump` loop with the IR's first
//!    back-edge) — left bytes to `dst`, right bytes to `dst + len_l`. A real
//!    Floor-core copy: freestanding-compatible, no libc `memcpy` import;
//! 5. the result is [`ExprKind::StrValue`]`(dst, total)` — the unchanged
//!    `(ptr, len)` value shape.
//!
//! An **untyped** `+` (the unchecked mock sliver) stays the transitional
//! `BinaryOp`, dispatched by shape in codegen (scalar arithmetic) — an
//! untyped String-shaped `+` is now an honest codegen error, not a
//! shape-guessed concat.

use ck_hir::{ExprId as HirExprId, LocalId};
use ck_span::Span;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, LetBinding, ScalarBinOp, StmtKind, Terminator};
use crate::layout::ValueRepr;

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Desugar a String-typed `lhs + rhs` (see the module docs). Splits the
    /// current block (the copy loops own their own blocks) and returns the
    /// [`ExprKind::StrValue`] result; on return the current block is the
    /// second copy loop's exit.
    pub(super) fn lower_string_concat(
        &mut self,
        hid: HirExprId,
        lhs: HirExprId,
        rhs: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let l = self.lower_expr(lhs)?;
        let r = self.lower_expr(rhs)?;
        let (l_ptr, l_len) = self.bind_str_pair(l, self.hir.expr(lhs).span);
        let (r_ptr, r_len) = self.bind_str_pair(r, self.hir.expr(rhs).span);

        // total = len_l + len_r
        let a = self.local_ref(l_len, span);
        let b = self.local_ref(r_len, span);
        let sum = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Add,
                ty: ck_hir::LeafRepr::word_int(),
                a,
                b,
            },
            span,
        );
        let total = self.bind_scalar(sum, span);

        // dst = the ONE arena allocation of `total` bytes, typed String —
        // the shared FS5-Arena desugaring (`alloc_lower`): the `Alloc` node
        // on the unarmed paths, a `Call(Arena::alloc)` + raise check armed.
        let size = self.local_ref(total, span);
        let dst = self.arena_alloc_local(hid, size, span)?;

        // Copy the left bytes to dst[0..len_l], the right to dst + len_l.
        self.byte_copy_loop(dst, l_ptr, l_len, span);
        let base = self.local_ref(dst, span);
        let index = self.local_ref(l_len, span);
        let tail = self.builder.alloc(
            ExprKind::Offset {
                base,
                index,
                stride: 1,
            },
            span,
        );
        let dst_tail = self.bind_scalar(tail, span);
        self.byte_copy_loop(dst_tail, r_ptr, r_len, span);

        let ptr = self.local_ref(dst, span);
        let len = self.local_ref(total, span);
        let id = self.builder.alloc(ExprKind::StrValue { ptr, len }, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Bind a one-word value to a fresh synthetic local and return it.
    /// `pub(super)` so the FS5-Arena desugaring (`alloc_lower`) shares it.
    pub(super) fn bind_scalar(&mut self, value: ExprId, span: Span) -> LocalId {
        let local = self.fresh_local();
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(local)),
                value,
            },
            span,
        );
        self.local_words.insert(local, 1);
        local
    }

    /// Split a two-word String value into `(ptr, len)` scalar locals via the
    /// LC4 [`LetBinding::StrPair`] bind. `pub(super)` so the FS-test string
    /// forms (`test_lower`: `append_str` / `str_len`) share it.
    pub(super) fn bind_str_pair(&mut self, value: ExprId, span: Span) -> (LocalId, LocalId) {
        let ptr = self.fresh_local();
        let len = self.fresh_local();
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::StrPair { ptr, len },
                value,
            },
            span,
        );
        self.local_words.insert(ptr, 1);
        self.local_words.insert(len, 1);
        (ptr, len)
    }

    /// Lay a byte-copy loop `for i in 0..len { dst[i] = src[i] }` from the
    /// current block: `head(i)` branches on `i < len` into `body` (one byte
    /// `Load`/`Store` at `base + i`, then the back-edge `Jump head [i + 1]`)
    /// or `exit`. A zero `len` skips the body entirely. The head's param is
    /// materialized by the entry jump (an earlier block), so codegen's
    /// first-jump param rule holds despite the back-edge. On return the
    /// current block is `exit`. `pub(super)` so the FS-test `append_str`
    /// form (`test_lower`) reuses the ONE byte-copy machinery.
    pub(super) fn byte_copy_loop(&mut self, dst: LocalId, src: LocalId, len: LocalId, span: Span) {
        let head = self.builder.create_block(span);
        let body = self.builder.create_block(span);
        let exit = self.builder.create_block(span);
        let i = self.fresh_local();
        self.builder.add_param(head, i);
        self.local_words.insert(i, 1);

        let zero = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(0)), span);
        let entry = self.current;
        self.builder.terminate(
            entry,
            Terminator::Jump {
                block: head,
                args: vec![zero],
            },
        );

        // head: i < len ? body : exit
        let a = self.local_ref(i, span);
        let b = self.local_ref(len, span);
        let cond = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Lt,
                ty: ck_hir::LeafRepr::word_int(),
                a,
                b,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(cond, bool_ty);
        self.builder.terminate(
            head,
            Terminator::Branch {
                cond,
                then_block: body,
                else_block: exit,
            },
        );

        // body: dst[i] = src[i]; jump head(i + 1) — the back-edge.
        self.current = body;
        self.emit_copy_body((dst, src, i), (body, head), span);
        self.current = exit;
    }

    /// Fill the copy loop's body block: one byte `Load`/`Store` at
    /// `base + i`, then the back-edge `Jump head [i + 1]`. `locals` is
    /// `(dst, src, i)`; `blocks` is `(body, head)`.
    fn emit_copy_body(
        &mut self,
        locals: (LocalId, LocalId, LocalId),
        blocks: (crate::floor_ir::BlockId, crate::floor_ir::BlockId),
        span: Span,
    ) {
        let (dst, src, i) = locals;
        let (body, head) = blocks;
        let src_addr = self.byte_address(src, i, span);
        let byte = self.builder.alloc(
            ExprKind::Load {
                addr: src_addr,
                offset: 0,
                repr: ValueRepr::Byte,
            },
            span,
        );
        let dst_addr = self.byte_address(dst, i, span);
        let store = self.builder.alloc(
            ExprKind::Store {
                addr: dst_addr,
                offset: 0,
                value: byte,
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(store), span);
        let i_read = self.local_ref(i, span);
        let one = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(1)), span);
        let next = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Add,
                ty: ck_hir::LeafRepr::word_int(),
                a: i_read,
                b: one,
            },
            span,
        );
        self.builder.terminate(
            body,
            Terminator::Jump {
                block: head,
                args: vec![next],
            },
        );
    }

    /// `base + i * 1` — the `i`-th byte's address.
    fn byte_address(&mut self, base: LocalId, i: LocalId, span: Span) -> ExprId {
        let base = self.local_ref(base, span);
        let index = self.local_ref(i, span);
        self.builder.alloc(
            ExprKind::Offset {
                base,
                index,
                stride: 1,
            },
            span,
        )
    }
}
