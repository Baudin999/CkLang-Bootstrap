//! The arena-allocation desugaring (FS5-Arena) — the ONE place the pass
//! decides how "this value lives in the arena" lowers, shared by the LC4
//! producers (`str_lower`'s concat buffer, `list_lower`'s element buffer).
//!
//! **Inert** ([`super::ArenaFacts`] unarmed — a closure without the live
//! `Arena.ck`, or a pre-armed unit test): the allocation stays the
//! [`ExprKind::Alloc`] node, which codegen REJECTS honestly since FS8 (the
//! `ck_rt_alloc` leaf it used to map to is deleted).
//!
//! **Armed** (every real path — the driver located the live stdlib's CkLang
//! `Arena::alloc`): the allocation desugars to an ordinary user-fn call —
//! the `docs/lowering.md` §4 seam, closed:
//!
//! 1. `base = Load(arena cell)` — the installed arena's region base, read from
//!    the current-arena cell ([`crate::arena_cell`]; the entry wrapper stored
//!    `Arena::install()`'s result there before the body ran);
//! 2. `Call(Arena::alloc, [base, size])`, bound to a synthetic local — typed
//!    with the allocated value's checked type, exactly as the `Alloc` node
//!    was stamped;
//! 3. the LC10 **post-call raise check** ([`super::raise_prop`]) —
//!    `Arena::alloc`'s OOM is a REAL `Panic::raise`, so the pending-raise
//!    walk runs the frame's defers, can land in a `trap`, and otherwise
//!    propagates to the entry boundary's crash report.

use ck_hir::{ExprId as HirExprId, ItemRef, LocalId, Resolution};
use ck_span::Span;

use crate::arena_cell;
use crate::floor_ir::{ExprId, ExprKind, LetBinding, StmtKind};
use crate::layout::ValueRepr;

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Bind a one-word value to a fresh synthetic local and return it — the
    /// shared scalar-bind helper the arena desugaring threads its intermediate
    /// `Load`s / calls through.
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

    /// Desugar one arena allocation of `size` bytes (an already-lowered
    /// one-word size expression), returning the synthetic local bound to the
    /// allocated block's base pointer. `hid` is the allocated construct's HIR
    /// node — its checked type stamps the allocation (the arena-footprint
    /// walk / layout law read it), exactly as before.
    pub(super) fn arena_alloc_local(
        &mut self,
        hid: HirExprId,
        size: crate::floor_ir::ExprId,
        span: Span,
    ) -> Result<LocalId, LowerError> {
        let Some(alloc_fn) = self.arena_facts.alloc_target() else {
            let alloc = self.builder.alloc(ExprKind::Alloc { size }, span);
            self.record_type(alloc, hid);
            self.builder.record_alloc_factor(alloc, self.loop_factor);
            return Ok(self.bind_scalar(alloc, span));
        };
        // arena = Load(arena cell) — the installed arena's whole `Region`
        // value, its two flattened words `{ offset, size }` (FC-a). The cell
        // holds both (the entry install wrote them from the real
        // `Alloc::os_acquire` Region); `Arena::alloc(arena: Region, bytes)`
        // takes the `Region` by value, so its callee ABI expects those two
        // words followed by `bytes`. Load and pass both, so the caller's
        // flattened arg sequence matches the callee ABI.
        let offset_slot = self
            .builder
            .cell_base(arena_cell::SYMBOL, arena_cell::SIZE, span);
        let offset_load = self.builder.alloc(
            ExprKind::Load {
                addr: offset_slot,
                offset: 0,
                repr: ValueRepr::Int,
            },
            span,
        );
        let arena_offset = self.bind_scalar(offset_load, span);
        let size_slot = self
            .builder
            .cell_base(arena_cell::SYMBOL, arena_cell::SIZE, span);
        let size_load = self.builder.alloc(
            ExprKind::Load {
                addr: size_slot,
                offset: 8,
                repr: ValueRepr::Int,
            },
            span,
        );
        let arena_size = self.bind_scalar(size_load, span);
        // Call(Arena::alloc, [arena.offset, arena.size, bytes]) — an ordinary
        // user-fn call; the driver discovers + lowers the callee cross-module
        // like a provider. The `Region` argument crosses as its flattened words
        // (FC-a), so the caller passes them positionally ahead of `bytes`.
        let callee = self
            .builder
            .alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(alloc_fn))), span);
        let offset_ref = self.local_ref(arena_offset, span);
        let size_ref = self.local_ref(arena_size, span);
        let call = self.builder.alloc(
            ExprKind::Call {
                callee,
                args: vec![offset_ref, size_ref, size],
            },
            span,
        );
        self.record_type(call, hid);
        // MA1.2: a site inside a loop runs up to `loop_factor` times — the
        // footprint walk prices it × the factor (plan.md §4's loop-sizing
        // rule; frame slots stay ×1 by construction).
        self.builder.record_alloc_factor(call, self.loop_factor);
        let block = self.bind_scalar(call, span);
        // Arena::alloc may raise (OOM) — the sanctioned post-call check.
        self.emit_post_call_check(span)?;
        Ok(block)
    }
}
