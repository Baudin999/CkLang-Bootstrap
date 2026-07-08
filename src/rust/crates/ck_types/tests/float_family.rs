//! A1 (`plan_values.md` §10 "Phase A") — the machine-verifiable proof that the
//! `f*` scalar family (`f8`/`f16`/`f32`/`f64`) landed in [`ck_types::Primitive`]
//! symmetric with the integer widths: each width exists, is a **distinct type**,
//! and has **no width coercion** to any other float (exactly like `I32` ≠ `I64`).
//!
//! No float lowers yet — this is a front-end type-family completion; A3 owns
//! making floats run. This proof mirrors the inline
//! `distinct_integer_widths_do_not_coerce` test in `lib.rs`.

use ck_hir::Interner;
use ck_types::{Primitive, Ty, assignable, display};

/// Every `f*` width is a distinct type with no coercion in either direction.
#[test]
fn float_family_is_symmetric_and_distinct() {
    let widths = [
        Primitive::F8,
        Primitive::F16,
        Primitive::F32,
        Primitive::F64,
    ];
    for &a in &widths {
        let ta = Ty::Primitive(a);
        // Identity holds (assignability case 1).
        assert!(assignable(&ta, &ta));
        for &b in &widths {
            if a == b {
                continue;
            }
            let tb = Ty::Primitive(b);
            // Distinct types, no coercion in either direction.
            assert_ne!(ta, tb);
            assert!(!assignable(&ta, &tb));
            assert!(!assignable(&tb, &ta));
        }
    }
}

/// The family renders with its **canonical lowercase** source-name spelling
/// (A4c: the fixed-width scalars are lowercase-only).
#[test]
fn float_family_renders_its_source_names() {
    let i = Interner::new();
    assert_eq!(
        format!("{}", display(&Ty::Primitive(Primitive::F8), &i)),
        "f8"
    );
    assert_eq!(
        format!("{}", display(&Ty::Primitive(Primitive::F16), &i)),
        "f16"
    );
    assert_eq!(
        format!("{}", display(&Ty::Primitive(Primitive::F32), &i)),
        "f32"
    );
    assert_eq!(
        format!("{}", display(&Ty::Primitive(Primitive::F64), &i)),
        "f64"
    );
}
