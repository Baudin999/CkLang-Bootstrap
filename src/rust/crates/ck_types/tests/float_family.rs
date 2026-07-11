//! A1 (`plan_values.md` §10 "Phase A") — the machine-verifiable proof that the
//! `f*` scalar family (`f8`/`f16`/`f32`/`f64`) is a set of **distinct declared
//! leaf types**: each width is its own `Floor.ck` leaf `newtype` (here
//! registered exactly as resolve registers a `{ size, signed, float }`
//! declaration), a distinct `Ty::Nominal`, with **no width coercion** to any
//! other float (exactly like `i32` ≠ `i64`).
//!
//! Post-`slice_primitives` there is no `Primitive` enum to land the family in:
//! the family IS four leaf declarations, and this proof exercises them through
//! the same registration + display surface the compiler uses.

use ck_hir::{Interner, LeafRepr, TypeData, TypeId};
use ck_span::{BytePos, FileId, Span};
use ck_types::{Ty, assignable, display};

/// Register the four float leaves the way resolve registers a `Floor.ck`
/// declaration, returning their ids in width order.
fn float_leaves(interner: &mut Interner) -> Vec<TypeId> {
    let span = Span::new(FileId(0), BytePos(0), BytePos(0));
    [("f8", 8u64), ("f16", 16), ("f32", 32), ("f64", 64)]
        .into_iter()
        .map(|(name, size)| {
            let sym = interner.intern(name);
            let id = interner.alloc_type(TypeData { name: sym, span });
            interner.register_leaf(
                id,
                sym,
                LeafRepr {
                    size,
                    signed: false,
                    float: true,
                },
            );
            id
        })
        .collect()
}

/// Every `f*` width is a distinct type with no coercion in either direction.
#[test]
fn float_family_is_symmetric_and_distinct() {
    let mut interner = Interner::new();
    let widths: Vec<Ty> = float_leaves(&mut interner)
        .into_iter()
        .map(|id| Ty::nominal(id, Vec::new()))
        .collect();
    for ta in &widths {
        // Identity holds (assignability case 1).
        assert!(assignable(ta, ta));
        for tb in &widths {
            if ta == tb {
                continue;
            }
            // Distinct types, no coercion in either direction.
            assert!(!assignable(ta, tb));
            assert!(!assignable(tb, ta));
        }
    }
}

/// The family renders with its **canonical lowercase** source-name spelling
/// (A4c) — a leaf is an ordinary nominal, displayed by its declared name.
#[test]
fn float_family_renders_its_source_names() {
    let mut interner = Interner::new();
    let ids = float_leaves(&mut interner);
    for (id, expected) in ids.into_iter().zip(["f8", "f16", "f32", "f64"]) {
        let ty = Ty::nominal(id, Vec::new());
        assert_eq!(format!("{}", display(&ty, &interner)), expected);
    }
}
