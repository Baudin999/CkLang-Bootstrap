//! LC8 — the `Floor::call_indirect` leaf's declared signature (owner ruling
//! #32, 2026-08-13), pinned. Split out of `floor_ir.rs` for the R3 file cap.

use crate::floor_ir::IndirectSig;

/// The `Floor::call_indirect` leaf's declaration (owner ruling #32): its own
/// CkLang signature is `(f: Address) -> Unit`, so the CALLEE it declares
/// takes no operand past the callee word and returns nothing.
///
/// Pinned because this value used to be a hardcoded empty Cranelift
/// signature conjured in `ck_codegen`'s emit — right in value, dishonest in
/// mechanism. It is now a declaration, and this is what it says.
#[test]
fn the_leaf_declares_a_unit_callee() {
    let sig = IndirectSig::unit();
    assert!(sig.params.is_empty(), "no operand past the callee word");
    assert!(sig.ret.is_none(), "a `Unit` callee returns nothing");
}

/// A wider producer declares its own signature — the leaf is untouched.
/// This is the shape `CallIndirect` carries and the reason the widening is
/// producer-side only.
#[test]
fn a_wider_producer_declares_its_own_signature() {
    let wide = IndirectSig {
        params: vec![crate::layout::ValueRepr::Int, crate::layout::ValueRepr::Int],
        ret: Some(crate::layout::ValueRepr::Int),
    };
    assert_ne!(wide, IndirectSig::unit());
    assert_eq!(wide.params.len(), 2);
}
