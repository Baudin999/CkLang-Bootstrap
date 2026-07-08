//! The built-in scalar [`Primitive`] type family and its behavior.
//!
//! Behavior lives **on the type**: a primitive's display name, its frame byte
//! width, the spelling it is named by, and its numeric-literal-pin membership
//! are all [`Primitive`] methods here — not free functions scattered across
//! unrelated modules. Adding a value-type scalar width (e.g. the `f*` family,
//! `plan_values.md` §3a) is therefore a **one-file edit**: the variant plus its
//! arm in [`name`](Primitive::name) / [`scalar_width`](Primitive::scalar_width)
//! / [`from_name`](Primitive::from_name) / [`is_float`](Primitive::is_float),
//! never a four-file shotgun edit.

/// A built-in scalar type.
///
/// `Int` is the default integer: a literal with no contextual type infers
/// `Int`. The concrete integer-width set (`I32` / `I64` / `U16` / …) is
/// **provisional** — pending the stdlib pass
/// (`docs/stdlib/type_primitives.md`) — and is modelled here only as far as the
/// assignability rules need it: distinct widths are distinct types with **no
/// coercion** between them (`I32` is not assignable to `I64`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Primitive {
    /// The default integer; its concrete width pins later.
    Int,
    /// Provisional fixed-width integers (the stdlib pass settles the full set).
    I32,
    I64,
    /// The byte — the third `Memory` machine-op width (MA1.4): `load::<U8>`
    /// zero-extends to the word, `store::<U8>` truncates, `size_of::<U8>` = 1.
    U8,
    U16,
    Bool,
    Char,
    /// The `f*` scalar family — one IEEE float word each, symmetric with the
    /// integer widths above (`f8`/`f16`/`f32`/`f64`; `docs/types.md` §"Built-in
    /// primitives", `plan_values.md` §3a). Distinct types with **no width
    /// coercion** between them, exactly like `I32` ≠ `I64`. Front-end only
    /// today: no float lowers (a float literal is still `Unsupported` and no
    /// `ValueRepr` float kind exists) — `plan_values.md` A3 owns making them run.
    F8,
    F16,
    F32,
    F64,
}

impl Primitive {
    /// This primitive's manifest display spelling — the source-name a
    /// diagnostic renders it by (`Int`, `F32`, …).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Primitive::Int => "Int",
            Primitive::I32 => "I32",
            Primitive::I64 => "I64",
            Primitive::U8 => "U8",
            Primitive::U16 => "U16",
            Primitive::Bool => "Bool",
            Primitive::Char => "Char",
            Primitive::F8 => "F8",
            Primitive::F16 => "F16",
            Primitive::F32 => "F32",
            Primitive::F64 => "F64",
        }
    }

    /// The fixed byte width of this scalar in the static frame layout: `Int` /
    /// `I64` / `F64` are one 8-byte word (codegen lays `Int` out as an `i64`);
    /// `I32` / `F32` / `Char` are 4; `U16` / `F16` are 2; `U8` / `F8` / `Bool`
    /// are 1 — the `f*` family's widths mirror the integer family's. The
    /// sub-word widths are the natural machine widths; codegen does not yet emit
    /// these field kinds (and no float lowers at all yet — `plan_values.md` A3),
    /// so when it does the inter-field **alignment** must be reconciled at the
    /// layout site (today every codegen-emitted field is an 8-byte multiple, so
    /// no padding is modelled).
    #[must_use]
    pub const fn scalar_width(self) -> u64 {
        match self {
            Primitive::Int | Primitive::I64 | Primitive::F64 => 8,
            Primitive::I32 | Primitive::F32 | Primitive::Char => 4,
            Primitive::U16 | Primitive::F16 => 2,
            Primitive::U8 | Primitive::F8 | Primitive::Bool => 1,
        }
    }

    /// The primitive a built-in type **spelling** names, if any (`"F32"` →
    /// `F32`). `String` / `EmptyString` / `Unit` / `Nothing` are `Ty`-level
    /// built-ins, not primitives, so they are **not** handled here — the lift
    /// layer ([`crate::lift`]) maps those spellings itself.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Primitive> {
        Some(match name {
            "Int" => Primitive::Int,
            "I32" => Primitive::I32,
            "I64" => Primitive::I64,
            "U8" => Primitive::U8,
            "U16" => Primitive::U16,
            "F8" => Primitive::F8,
            "F16" => Primitive::F16,
            "F32" => Primitive::F32,
            "F64" => Primitive::F64,
            "Bool" => Primitive::Bool,
            "Char" => Primitive::Char,
            _ => return None,
        })
    }

    /// Whether this is a member of the `f*` scalar family (`f8`/`f16`/`f32`/
    /// `f64`) — equivalently, the widths a float literal may pin to. The float
    /// widths do **not** coerce; this is a family-membership predicate, never a
    /// coercion.
    #[must_use]
    pub const fn is_float(self) -> bool {
        matches!(
            self,
            Primitive::F8 | Primitive::F16 | Primitive::F32 | Primitive::F64
        )
    }

    /// Whether a bare **integer** literal may pin to this primitive. The set is
    /// the frozen v0 policy (`Int` / `I32` / `I64` / `U16` — `U8` deliberately
    /// excluded); the integer family (`plan_values.md` §3b) owns widening it.
    /// Distinct from "is an integer width."
    #[must_use]
    pub const fn accepts_int_literal(self) -> bool {
        matches!(
            self,
            Primitive::Int | Primitive::I32 | Primitive::I64 | Primitive::U16
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Primitive;

    /// Every variant's `name` round-trips through `from_name`.
    #[test]
    fn name_and_from_name_round_trip() {
        let all = [
            Primitive::Int,
            Primitive::I32,
            Primitive::I64,
            Primitive::U8,
            Primitive::U16,
            Primitive::Bool,
            Primitive::Char,
            Primitive::F8,
            Primitive::F16,
            Primitive::F32,
            Primitive::F64,
        ];
        for p in all {
            assert_eq!(Primitive::from_name(p.name()), Some(p));
        }
        assert_eq!(Primitive::from_name("String"), None);
        assert_eq!(Primitive::from_name("Nope"), None);
    }

    /// The `f*` family's widths mirror the integer family's; `is_float` names
    /// exactly the family.
    #[test]
    fn float_family_widths_and_membership() {
        assert_eq!(Primitive::F8.scalar_width(), 1);
        assert_eq!(Primitive::F16.scalar_width(), 2);
        assert_eq!(Primitive::F32.scalar_width(), 4);
        assert_eq!(Primitive::F64.scalar_width(), 8);
        for p in [
            Primitive::F8,
            Primitive::F16,
            Primitive::F32,
            Primitive::F64,
        ] {
            assert!(p.is_float());
            assert!(!p.accepts_int_literal());
        }
        for p in [
            Primitive::Int,
            Primitive::I32,
            Primitive::Char,
            Primitive::U8,
        ] {
            assert!(!p.is_float());
        }
    }
}
