//! Scalar-leaf classification — the checker's view of the declared scalars.
//!
//! There is **no scalar tag in the type IR**: a scalar is an ordinary
//! [`Ty::Nominal`] whose `TypeId` names a `Floor.ck` leaf `newtype`, and its
//! machine facts are the interner-registered [`LeafRepr`] (`{ size, signed,
//! float }`) — never a spelling, never a per-name arm (`slice_primitives.md`
//! Step 4; `plan_values_02.md` §4a). Every predicate here is a function of the
//! repr plus, where the language ties a literal *form* to a *named* leaf
//! (`true` → `Bool`, `'c'` → `Char`), an identity test against the well-known
//! id the interner resolves — the spellings themselves live in exactly one
//! place, `ck_hir::leaf` (the registry's home).

use ck_hir::{Interner, LeafRepr, TypeId};

use crate::Ty;

/// The machine repr of `ty`, if it is a declared scalar leaf (a
/// [`Ty::Nominal`] whose id is leaf-registered). `None` for every other type.
#[must_use]
pub fn leaf_repr_of(ty: &Ty, interner: &Interner) -> Option<LeafRepr> {
    leaf_of(ty, interner).map(|(_, repr)| repr)
}

/// The `(TypeId, LeafRepr)` of a scalar-leaf type, if `ty` is one.
#[must_use]
pub(crate) fn leaf_of(ty: &Ty, interner: &Interner) -> Option<(TypeId, LeafRepr)> {
    let Ty::Nominal { id, args } = ty else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    interner.leaf_repr(*id).map(|repr| (*id, repr))
}

/// Whether `ty` is the **default integer word** — the `{64, signed, int}`
/// leaf (`i64`, what `Types.ck`'s `Int` aliases). The shape test behind every
/// old `Int | I64` arm; a shape, never a name.
#[must_use]
pub fn is_word_int_ty(ty: &Ty, interner: &Interner) -> bool {
    leaf_repr_of(ty, interner).is_some_and(LeafRepr::is_word_int)
}

/// Whether `ty` is a float-family scalar leaf (`f8`…`f64`).
#[must_use]
pub(crate) fn is_float_scalar(ty: &Ty, interner: &Interner) -> bool {
    leaf_repr_of(ty, interner).is_some_and(|r| r.float)
}

/// Whether `ty` is the declared `Bool` leaf (identity against the well-known
/// id — the `true`/`false` literal-form tie).
#[must_use]
pub(crate) fn is_bool_ty(ty: &Ty, interner: &Interner) -> bool {
    matches!((leaf_of(ty, interner), interner.bool_leaf()),
        (Some((id, _)), Some(bool_id)) if id == bool_id)
}

/// Whether an **integer** literal may coerce to `ty` (the `21::<u8>` turbofish
/// surface, `plan_values_02.md` §1b/§1.4) — any integer-repr scalar leaf,
/// `Char` and `bit` included. The literal's VALUE must still fit the leaf
/// (owner ruling 2026-09-29: `5::bit` and `258::u8` are refused, never
/// truncated; [`crate::coerce::refuse_unfit_known`]); this answers only whether
/// the class admits an integer at all. Only `Bool` is out: a digit is
/// not a truth value (`true`/`false` are its literals), the same
/// truth-converts-to-nothing line [`is_intlike`] draws. Cross-class int↔float
/// stays rejected — no `ireduce` exists between the families.
#[must_use]
pub(crate) fn accepts_int_literal(ty: &Ty, interner: &Interner) -> bool {
    let Some((_, repr)) = leaf_of(ty, interner) else {
        return false;
    };
    !repr.float && !is_bool_ty(ty, interner)
}

/// Whether `ty` is in the **integral value-conversion class** the value
/// turbofish converts within (B1/B3): a non-float leaf wider than one bit
/// (`bit` carries no arithmetic width conversion) that is not `Bool` (a truth
/// value converts to nothing). `Char` is in the class — an explicit
/// `Char↔u32`/`Int` pin is a same-class repr change.
#[must_use]
pub(crate) fn is_intlike(ty: &Ty, interner: &Interner) -> bool {
    let Some((_, repr)) = leaf_of(ty, interner) else {
        return false;
    };
    !repr.float && repr.size > 1 && !is_bool_ty(ty, interner)
}

/// Whether a scalar of type `from` coerces into the scalar type `to` by §1.4's
/// scalar clause: float into float, or integral into integral
/// ([`is_intlike`], `Char` included). The ONE class test, shared by the
/// coercion surfaces (`value_turbofish::coerce_scalar_into`) and the
/// element-wise coercion of a list literal ([`crate::coerce`]), so a list
/// element converts under exactly the law a scalar does.
#[must_use]
pub(crate) fn same_class(from: &Ty, to: &Ty, interner: &Interner) -> bool {
    (is_float_scalar(from, interner) && is_float_scalar(to, interner))
        || (is_intlike(from, interner) && is_intlike(to, interner))
}

/// Whether a value of type `from` bound into a slot of type `to` crosses a
/// class: `let x: Int = "hi"`, `let b: Bool = 1`, `let s: String = 7`,
/// `let a: RecordA = make_b()`. Both sides must be nominal and at least one a
/// scalar leaf or a record; a generic, a union, a tuple or `Unknown` is
/// another clause's business.
///
/// The classes are truth (`Bool`), float, integral, each record type, and
/// every other nominal. Integral here is every leaf an integer literal enters
/// ([`accepts_int_literal`]), so `bit` counts: `let b: bit = 1` is a fit
/// question (E0764 for `5`), not a class one. A record is a class of its own,
/// type arguments included: a record value knows its type and no record
/// converts into another, so the slot refuses what the argument boundary
/// refuses. The caller asks [`crate::assignable`] first, so `Bool` into
/// `Bool` never reaches this.
#[must_use]
pub(crate) fn crosses_class(from: &Ty, to: &Ty, interner: &Interner) -> bool {
    #[derive(PartialEq)]
    enum Class<'t> {
        Truth,
        Float,
        Integral,
        Record(&'t Ty),
        Other,
    }
    fn class<'t>(ty: &'t Ty, interner: &Interner) -> Class<'t> {
        match leaf_repr_of(ty, interner) {
            None if matches!(ty, Ty::Nominal { id, .. } if interner.is_record(*id)) => {
                Class::Record(ty)
            }
            None => Class::Other,
            Some(_) if is_bool_ty(ty, interner) => Class::Truth,
            Some(repr) if repr.float => Class::Float,
            Some(_) => Class::Integral,
        }
    }
    let both_nominal = matches!(from, Ty::Nominal { .. }) && matches!(to, Ty::Nominal { .. });
    let (a, b) = (class(from, interner), class(to, interner));
    both_nominal && (a != Class::Other || b != Class::Other) && a != b
}

/// The declared `Bool` leaf as a [`Ty`] — what a `true`/`false` literal, a
/// condition, and a comparison result type as. [`Ty::Unknown`] (fail-soft,
/// absorbing) until the floor unit is loaded.
#[must_use]
pub fn bool_ty(interner: &Interner) -> Ty {
    nominal_or_unknown(interner.bool_leaf())
}

/// The declared `Char` leaf as a [`Ty`] (the `'c'` literal's type).
#[must_use]
pub fn char_ty(interner: &Interner) -> Ty {
    nominal_or_unknown(interner.char_leaf())
}

/// The **default integer** leaf as a [`Ty`] — what a bare integer literal
/// synthesizes to (`i64`; `Types.ck`'s `Int` aliases it, so an `Int`
/// annotation lifts to the identical type).
#[must_use]
pub fn default_int_ty(interner: &Interner) -> Ty {
    nominal_or_unknown(interner.default_int_leaf())
}

/// The **default float** leaf as a [`Ty`] — what a bare float literal
/// synthesizes to (`f64`).
#[must_use]
pub fn default_float_ty(interner: &Interner) -> Ty {
    nominal_or_unknown(interner.default_float_leaf())
}

/// The **machine-word** leaf as a [`Ty`] — the type `usize` aliases
/// ([`Interner::word_leaf`], `plan_sizes.md` decision B), and so the type
/// `sizeof::<T>()` returns and a type's `.size` / `.bits` attribute answers
/// in. Reached by id like every other well-known leaf; the spelling lives in
/// `ck_hir::leaf` alone.
#[must_use]
pub fn word_ty(interner: &Interner) -> Ty {
    nominal_or_unknown(interner.word_leaf())
}

fn nominal_or_unknown(id: Option<TypeId>) -> Ty {
    id.map_or(Ty::Unknown, |id| Ty::nominal(id, Vec::new()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ck_hir::{Interner, LeafRepr, TypeData};
    use ck_span::{BytePos, FileId, Span};

    /// Register the sixteen sanctioned scalar leaves into a test interner —
    /// the fixture twin of loading `Floor.ck` (`tests/corpus/stdlib`), used by
    /// every checker unit test that types a literal or a condition. The
    /// spellings mirror the live floor's declarations one-for-one.
    pub(crate) fn register_test_leaves(interner: &mut Interner) {
        let leaves: &[(&str, u64, bool, bool)] = &[
            ("i8", 8, true, false),
            ("i16", 16, true, false),
            ("i32", 32, true, false),
            ("i64", 64, true, false),
            ("u8", 8, false, false),
            ("u16", 16, false, false),
            ("u32", 32, false, false),
            ("u64", 64, false, false),
            ("f8", 8, false, true),
            ("f16", 16, false, true),
            ("f32", 32, false, true),
            ("f64", 64, false, true),
            ("Bool", 8, false, false),
            ("bit", 1, false, false),
            ("byte", 8, false, false),
            ("Char", 32, false, false),
        ];
        let span = Span::new(FileId(u32::MAX), BytePos(0), BytePos(0));
        for &(name, size, signed, float) in leaves {
            let sym = interner.intern(name);
            let id = interner.alloc_type(TypeData { name: sym, span });
            interner.register_leaf(
                id,
                sym,
                LeafRepr {
                    size,
                    signed,
                    float,
                },
            );
        }
        // The scalar aliases `Types.ck` declares, registered by the same
        // transparency law resolve applies (`type Int = i64`, …).
        for (alias, target) in [("Int", "i64"), ("Float", "f64"), ("Size", "u16")] {
            let target_sym = interner.intern(target);
            let leaf = interner
                .well_known_scalar(target_sym)
                .expect("target leaf registered above");
            let alias_sym = interner.intern(alias);
            interner.register_well_known_alias(alias_sym, leaf);
        }
    }

    #[test]
    fn classes_follow_the_repr_and_the_two_keyword_ties() {
        let mut i = Interner::new();
        register_test_leaves(&mut i);
        let ty = |name: &str, i: &mut Interner| {
            let sym = i.intern(name);
            Ty::nominal(i.well_known_scalar(sym).unwrap(), Vec::new())
        };
        // The default int is the i64 leaf and Int aliases it transparently.
        let int = default_int_ty(&i);
        assert_eq!(int, ty("i64", &mut i));
        assert_eq!(int, ty("Int", &mut i));
        assert!(is_word_int_ty(&int, &i));
        // Total 64-bit word contract: `u64`/`usize` is a word int too (a 64-bit
        // load/store/add moves the same 8 bytes irrespective of signedness), so
        // `Floor::load::<u64>` / `::<usize>` lower like `::<Int>`.
        assert!(is_word_int_ty(&ty("u64", &mut i), &i));
        // Int-literal coercion targets: the whole integer-repr class — the int
        // widths + bit + byte + Char (§1b/§1.4); never Bool (a digit is not a
        // truth value) and never the float family (cross-class has no ireduce).
        for name in ["i8", "u8", "u64", "bit", "byte", "Char", "Int", "Size"] {
            let t = ty(name, &mut i);
            assert!(accepts_int_literal(&t, &i), "{name} admits an int lit");
        }
        for name in ["Bool", "f32", "Float"] {
            let t = ty(name, &mut i);
            assert!(!accepts_int_literal(&t, &i), "{name} rejects");
        }
        // The turbofish integral class: int widths + Char; never Bool / bit.
        assert!(is_intlike(&ty("Char", &mut i), &i));
        assert!(is_intlike(&ty("u8", &mut i), &i));
        assert!(!is_intlike(&ty("Bool", &mut i), &i));
        assert!(!is_intlike(&ty("bit", &mut i), &i));
        // Float family by repr.
        assert!(is_float_scalar(&ty("f8", &mut i), &i));
        assert!(is_float_scalar(&default_float_ty(&i), &i));
        assert!(!is_float_scalar(&int, &i));
    }

    #[test]
    fn a_let_slot_crosses_a_class_only_between_classes() {
        let mut i = Interner::new();
        register_test_leaves(&mut i);
        let ty = |name: &str, i: &mut Interner| {
            let sym = i.intern(name);
            Ty::nominal(i.well_known_scalar(sym).unwrap(), Vec::new())
        };
        let span = Span::new(FileId(u32::MAX), BytePos(0), BytePos(0));
        let text_sym = i.intern("Text");
        let text = Ty::nominal(
            i.alloc_type(TypeData {
                name: text_sym,
                span,
            }),
            Vec::new(),
        );
        let (int, byte, bit) = (ty("Int", &mut i), ty("u8", &mut i), ty("bit", &mut i));
        let (truth, float, ch) = (ty("Bool", &mut i), ty("f64", &mut i), ty("Char", &mut i));
        // One class, integral, `bit` and `Char` included: a fit question.
        for to in [&byte, &bit, &ch] {
            assert!(!crosses_class(&int, to, &i));
        }
        // Across: text, truth and float, against the integers and each other.
        for (from, to) in [
            (&text, &int),
            (&int, &text),
            (&int, &truth),
            (&truth, &int),
            (&int, &float),
            (&float, &int),
            (&truth, &float),
        ] {
            assert!(crosses_class(from, to, &i));
        }
        // Two non-scalars, or an `Unknown`, are another clause's business.
        assert!(!crosses_class(&text, &text, &i));
        assert!(!crosses_class(&Ty::Unknown, &int, &i));
    }
}
