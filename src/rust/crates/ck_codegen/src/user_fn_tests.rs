//! Unit tests for the value-type fn-boundary ABI ([`super`]): the scalar
//! width-genuine crossing (B2) and the record flattened-word-sequence crossing
//! (FC-a). Split from `user_fn.rs` to hold that module under its R3 file-LoC
//! cap; the tests reach the module-private `abi_types` / `ret_types` through
//! `super::` exactly as when they lived inline.

use std::sync::Arc;

use super::abi_types;
use ck_hir::{LeafRepr, LeafReprs, Symbol, TypeId};
use ck_lower::layout::{Crossing, FieldSlot, RecordLayout, RecordLayouts, ValueRepr};
use ck_types::Ty;
use cranelift_codegen::ir::{Type, types};

/// The scalar fn-boundary ABI is **width-genuine** (B2): every scalar
/// leaf crosses as its REAL Cranelift width — a narrow int is a true
/// `I8`/`I16`/`I32`, NOT an `i64` flatten. This is the machine-checkable half
/// of the B2 mandate (the corpus gate proves it end-to-end at runtime); if a
/// future edit reintroduces the rejected i64-flatten ABI, this fails.
#[test]
fn scalar_params_cross_as_their_genuine_cranelift_width() {
    let p = types::I64; // pointer width (unused for scalar rows)
    // A snapshot with one leaf per repr under test, ids 0..n.
    let reprs: &[(u64, bool, bool)] = &[
        (8, false, false),  // u8
        (8, true, false),   // i8
        (16, false, false), // u16
        (16, true, false),  // i16
        (32, false, false), // u32
        (32, true, false),  // i32
        (64, true, false),  // i64 / Int
        (64, false, false), // u64
        (64, false, true),  // f64
        (32, false, true),  // f32
        (16, false, true),  // f16
    ];
    let mut leafs = LeafReprs::default();
    for (i, &(size, signed, float)) in reprs.iter().enumerate() {
        leafs.insert(
            TypeId(u32::try_from(i).unwrap()),
            LeafRepr {
                size,
                signed,
                float,
            },
        );
    }
    let empty = RecordLayouts::new();
    let row =
        |i: u32| -> Vec<Type> { abi_types(&Ty::nominal(TypeId(i), vec![]), p, &leafs, &empty) };
    // Narrow ints keep their real width — the whole point of B2.
    assert_eq!(row(0), vec![types::I8]);
    assert_eq!(row(1), vec![types::I8]);
    assert_eq!(row(2), vec![types::I16]);
    assert_eq!(row(3), vec![types::I16]);
    assert_eq!(row(4), vec![types::I32]);
    assert_eq!(row(5), vec![types::I32]);
    // The word-width ints stay one i64 (a bare `Int` is untouched).
    assert_eq!(row(6), vec![types::I64]);
    assert_eq!(row(7), vec![types::I64]);
    // Floats keep the A5a repr (f8/f16/f32 → F32; f64 → F64).
    assert_eq!(row(8), vec![types::F64]);
    assert_eq!(row(9), vec![types::F32]);
    assert_eq!(row(10), vec![types::F32]);
}

/// The fixture the FC-a gate below crosses: `Pair { a: Int, b: String }` under
/// `TypeId(10)` and `Outer { tag: u8, pair: Pair }` under `TypeId(11)`. The
/// `String` field is its declared two-word `(position, len)` descriptor —
/// [`Crossing::Flat`] — so the gate proves the flatten over the real shape a
/// `Types.ck` `newtype` field has, not a stand-in.
fn nested_record_layouts() -> RecordLayouts {
    let slot = |name, offset, repr| FieldSlot {
        name: Symbol(name),
        offset,
        repr,
        ty: None,
    };
    let u8_leaf = LeafRepr {
        size: 8,
        signed: false,
        float: false,
    };
    let descriptor = Arc::new(RecordLayout {
        fields: vec![slot(4, 0, ValueRepr::Int), slot(5, 8, ValueRepr::Int)],
        size: 16,
        crossing: Crossing::Flat,
    });
    // Inner record `Pair { a: Int, b: String }` — [I64, ptr, ptr].
    let inner = Arc::new(RecordLayout {
        fields: vec![
            slot(0, 0, ValueRepr::Int),
            slot(1, 8, ValueRepr::Flat(descriptor)),
        ],
        size: 24,
        crossing: Crossing::ByRef,
    });
    // Outer `Outer { tag: u8, pair: Pair }` — the nested record field
    // flattens into the inner's slots: [I8, I64, ptr, ptr].
    let outer = Arc::new(RecordLayout {
        fields: vec![
            slot(2, 0, ValueRepr::Scalar(u8_leaf)),
            slot(3, 1, ValueRepr::Record(Arc::clone(&inner))),
        ],
        size: 25,
        crossing: Crossing::ByRef,
    });
    let mut layouts = RecordLayouts::new();
    layouts.insert(TypeId(10), inner);
    layouts.insert(TypeId(11), outer);
    layouts
}

/// FC-a gate 1: a record's `abi_types` is exactly its `RecordLayout`'s slot
/// reprs, in order and fully flattened — a scalar field one word at its
/// genuine width, a `String` field its `(position, len)` pair, and a
/// **nested record** field its own flattened slots (recursively, owner
/// decision 3). Proven with a two-field POD whose second field is itself a
/// record; selection is on the layout shape, never a type name.
#[test]
fn record_crosses_as_its_flattened_ordered_word_sequence() {
    let p = types::I64; // pointer width
    let layouts = nested_record_layouts();
    let leafs = LeafReprs::default();
    let flat = |id| abi_types(&Ty::nominal(TypeId(id), vec![]), p, &leafs, &layouts);

    // A flat record is exactly its slot reprs, in order.
    assert_eq!(flat(10), vec![types::I64, p, p]);
    // The region law (§8 step 5): a record PARAMETER crosses by reference —
    // one pointer word, its base — while the by-value `abi_types` (returns)
    // stays the flattened sequence above.
    assert_eq!(
        super::param_abi_types(&Ty::nominal(TypeId(10), vec![]), p, &leafs, &layouts,),
        vec![p]
    );
    // A nested record is fully flattened, its nested slots inlined in order.
    assert_eq!(flat(11), vec![types::I8, types::I64, p, p]);
    // `ret_types` of a record is the same flattened list (a `Unit` is void).
    assert_eq!(
        super::ret_types(&Ty::nominal(TypeId(11), vec![]), p, &leafs, &layouts,),
        vec![types::I8, types::I64, p, p],
    );
}
