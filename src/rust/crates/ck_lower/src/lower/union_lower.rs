//! The **`or`-union tagged frame**'s construction tier (UN1) — how a value of
//! ONE member becomes a value of the union, and how a narrower union widens
//! into a wider one.
//!
//! The frame law itself lives in [`crate::layout::union`](crate::layout): word
//! 0 the member's own `TypeId` tag, then the member's words padded to the
//! widest case. Both moves below are the LC3/LC5 memory primitives and nothing
//! else — `FrameAlloc`, `Store` the tag, `Store`/copy the payload:
//!
//! - **lifting a member** (`Refusal::TooManyFiles` in an arm of a function
//!   returning `Tally or Refusal`) — one frame, the member's tag, its words at
//!   the payload offset. A member that is itself a FRAME (a record, a mixed
//!   union) is copied word-for-word, exactly as a `with`-update copies a base;
//!   copying is what keeps the union a value rather than a pointer to an arm's
//!   dead frame.
//! - **widening a union** (`Refusal::TooManyDecls or Tally` — an inner
//!   `if / else if`'s type — into the outer chain's wider union) — a plain
//!   frame copy. The tag is the member's own `TypeId`, so it already means the
//!   same thing in both frames and nothing is re-tagged.
//!
//! A value the pass cannot place in the frame is a spanned
//! [`LowerError::UnionValue`], never a guessed tag: a value typed as a
//! MULTI-member sub-union with a one-word repr (an all-bare `data` union — its
//! P2.3 word does not say which union member is live), or a member with no
//! `TypeId` to be a tag.

use std::sync::Arc;

use ck_hir::{ExprId as HirExprId, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, LetBinding, StmtKind};
use crate::layout::{self, PAYLOAD_OFFSET, RecordLayout, TAG_OFFSET, ValueRepr, WORD_BYTES};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// The [tagged frame](self) layout of `ty`, when `ty` is an `or`-union
    /// across families. `None` for every other type — a single `data` union
    /// included, whose value is one word by its own declaration's law.
    pub(super) fn union_frame_of_ty(&self, ty: &Ty) -> Option<Arc<RecordLayout>> {
        if !matches!(ty, Ty::Union(_)) {
            return None;
        }
        match layout::value_repr_of_ty(&self.builder, ty)? {
            ValueRepr::Record(frame) => Some(frame),
            _ => None,
        }
    }

    /// The union frame the HIR node `hid` was CHECKED at, if it was checked at
    /// an `or`-union across families.
    pub(super) fn union_frame_at(&self, hid: HirExprId) -> Option<Arc<RecordLayout>> {
        let ty = self.types.types.get(&hid)?.clone();
        self.union_frame_of_ty(&ty)
    }

    /// Re-present `value` — already lowered, and checked at the type of `from`
    /// — as a value of the union `into` occupies. A value already in `into`'s
    /// frame passes through untouched; a narrower union widens by a frame copy;
    /// a single member is lifted into a fresh frame. Anything else is the
    /// honest [`LowerError::UnionValue`].
    pub(super) fn lift_into_union(
        &mut self,
        value: ExprId,
        from: &Ty,
        into: (HirExprId, &Arc<RecordLayout>),
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (hid, into) = into;
        if let Some(inner) = self.union_frame_of_ty(from) {
            if inner.size == into.size {
                return Ok(value);
            }
            return Ok(self.widen_union_frame(value, (inner.size, into.size), hid, span));
        }
        let tag = layout::member_tag(from).ok_or(LowerError::UnionValue(span))?;
        let repr = layout::value_repr_of_ty(&self.builder, from);
        let payload_words = layout::member_words(repr.as_ref())
            .ok_or(LowerError::UnionValue(span))?
            .checked_mul(WORD_BYTES)
            .ok_or(LowerError::UnionValue(span))?;
        if PAYLOAD_OFFSET + payload_words > into.size {
            return Err(LowerError::UnionValue(span));
        }
        let base = self.bind_frame_base(hid, into.size, span);
        let konst = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(tag)), span);
        self.push_store(base, TAG_OFFSET, konst, span);
        match repr {
            // A FRAME member (a record, a mixed union) is a base pointer: its
            // words are copied in, so the union owns them and no arm's frame is
            // aliased past its block.
            Some(ValueRepr::Record(member)) => {
                let src = self.bind_word(value, span);
                for slot in &member.fields {
                    let load = self.load_word(src, slot.offset, slot.repr.clone(), span);
                    self.push_store(base, PAYLOAD_OFFSET + slot.offset, load, span);
                }
            }
            // Every other member IS its words (an `Int`, a bare variant's P2.3
            // tag, a `String`'s `(position, len)` pair) — one store moves them.
            _ => self.push_store(base, PAYLOAD_OFFSET, value, span),
        }
        Ok(self.local_ref(base, span))
    }

    /// Widen a narrower union's frame into a wider one: `from_size` bytes of
    /// words copied verbatim (the tag among them — a member's tag is its own
    /// `TypeId` and means the same in both frames), the extra payload words
    /// left uninitialized (never read: the tag decides which member is live).
    fn widen_union_frame(
        &mut self,
        value: ExprId,
        sizes: (u32, u32),
        hid: HirExprId,
        span: Span,
    ) -> ExprId {
        let (from_size, into_size) = sizes;
        let src = self.bind_word(value, span);
        let base = self.bind_frame_base(hid, into_size, span);
        for word in 0..from_size / WORD_BYTES {
            let offset = word * WORD_BYTES;
            let load = self.load_word(src, offset, ValueRepr::Int, span);
            self.push_store(base, offset, load, span);
        }
        self.local_ref(base, span)
    }

    /// Bind an already-lowered ONE-word value (a frame base pointer) to a fresh
    /// local, so the word is materialized once and every read below is a `Ref`
    /// — never a re-emission of the producing node.
    fn bind_word(&mut self, value: ExprId, span: Span) -> LocalId {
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

    /// `Load(Ref(base), offset, repr)` — one read off a frame local.
    pub(super) fn load_word(
        &mut self,
        base: LocalId,
        offset: u32,
        repr: ValueRepr,
        span: Span,
    ) -> ExprId {
        let addr = self.local_ref(base, span);
        self.builder
            .alloc(ExprKind::Load { addr, offset, repr }, span)
    }
}
