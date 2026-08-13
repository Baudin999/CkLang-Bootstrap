//! The declared signature of an [`ExprKind::CallIndirect`](super::ExprKind::CallIndirect)
//! — extracted beside `scalar` / `stmt` for the R3 file cap.

use crate::layout::ValueRepr;

/// The **declared signature** of an [`ExprKind::CallIndirect`] (LC7): the
/// callee's parameter and return word shapes in the [`ValueRepr`] value law,
/// fixed at the call site (a pointer carries no signature at runtime — the
/// declaration IS the contract, exactly Cranelift's `call_indirect` shape).
/// Codegen maps each repr to its Cranelift type list mechanically; nothing is
/// re-derived. `ret: None` is a `Unit` callee (no return value).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IndirectSig {
    /// The parameter word shapes, in order (a multi-word repr — a `String`
    /// pair, a closure pair — occupies its word count in the flat ABI list).
    pub params: Vec<ValueRepr>,
    /// The return word shape, or `None` for a `Unit` callee.
    pub ret: Option<ValueRepr>,
}

impl IndirectSig {
    /// The `() -> ()` callee — no operand past the callee word, no result.
    ///
    /// What the `Floor::call_indirect` LEAF declares, read off its own CkLang
    /// signature exactly as `load<T>` reads its width off `T` (owner ruling
    /// #32, 2026-08-13). A wider producer does not touch the leaf: it emits
    /// [`ExprKind::CallIndirect`] carrying its own signature, through the same
    /// emit. Rationale: `ck_codegen::indirect`, `Floor.ck`'s leaf header.
    #[must_use]
    pub fn unit() -> Self {
        Self {
            params: Vec::new(),
            ret: None,
        }
    }
}
