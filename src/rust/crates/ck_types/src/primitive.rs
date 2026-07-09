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
    /// The signed widths `i8`/`i16`/`i32`/`i64` and unsigned `u8`/`u16`/`u32`/
    /// `u64` are distinct types with **no coercion** between them (B1 realizes
    /// in-program width conversion via the value turbofish, `plan_values.md`
    /// §3b/§10).
    I8,
    I16,
    I32,
    I64,
    /// The byte — the third `Memory` machine-op width (MA1.4): `load::<u8>`
    /// zero-extends to the word, `store::<u8>` truncates, `size_of::<u8>` = 1.
    U8,
    U16,
    U32,
    U64,
    Bool,
    Char,
    /// `bit` — a value ∈ {0, 1}, one 1-byte word over the `I8` machine repr it
    /// shares with `Bool`/`u8` (a **distinct primitive**, distinguished
    /// statically — owner 2026-07-09: "a bool is a bit with different
    /// arithmetic", same repr, a different operation set). It is NOT an integer
    /// (`is_integer()` is `false`) and NOT a float, but a `0`/`1` **int literal**
    /// pins to it ([`Self::accepts_int_literal`]); its {0, 1} domain is enforced
    /// at check time (E0740). Bitwise `& | ^ ~ << >>` are the B6 slice; B5 lands
    /// `bit` as a scalar value type with `==`/`!=` only (`plan_values.md` §2/§10).
    Bit,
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
    /// This primitive's **canonical** manifest display spelling — the source
    /// name a diagnostic renders it by. The fixed-width scalars are
    /// **lowercase-only** (`f32`, `u8`, `i64`; the canonical CkLang surface of
    /// `docs/types.md` §"Built-in primitives", locked by A4c); `Int` / `Bool` /
    /// `Char` stay capitalized. Kept a round-trip with
    /// [`from_name`](Primitive::from_name): `from_name(p.name()) == Some(p)`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Primitive::Int => "Int",
            Primitive::I8 => "i8",
            Primitive::I16 => "i16",
            Primitive::I32 => "i32",
            Primitive::I64 => "i64",
            Primitive::U8 => "u8",
            Primitive::U16 => "u16",
            Primitive::U32 => "u32",
            Primitive::U64 => "u64",
            Primitive::Bool => "Bool",
            Primitive::Char => "Char",
            Primitive::Bit => "bit",
            Primitive::F8 => "f8",
            Primitive::F16 => "f16",
            Primitive::F32 => "f32",
            Primitive::F64 => "f64",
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
            Primitive::Int | Primitive::I64 | Primitive::U64 | Primitive::F64 => 8,
            Primitive::I32 | Primitive::U32 | Primitive::F32 | Primitive::Char => 4,
            Primitive::I16 | Primitive::U16 | Primitive::F16 => 2,
            Primitive::I8 | Primitive::U8 | Primitive::F8 | Primitive::Bool | Primitive::Bit => 1,
        }
    }

    /// The primitive a built-in type **spelling** names, if any (`"f32"` →
    /// `F32`). The fixed-width scalars are **lowercase-only** (A4c: no dual
    /// spellings — an uppercase `"F32"` no longer resolves, so a stale pin
    /// fails loud instead of silently defaulting); `Int` / `Bool` / `Char` keep
    /// their capitalized spelling. `String` / `EmptyString` / `Unit` /
    /// `Nothing` are `Ty`-level built-ins, not primitives, so they are **not**
    /// handled here — the lift layer ([`crate::lift`]) maps those spellings
    /// itself.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Primitive> {
        Some(match name {
            "Int" => Primitive::Int,
            "i8" => Primitive::I8,
            "i16" => Primitive::I16,
            "i32" => Primitive::I32,
            "i64" => Primitive::I64,
            "u8" => Primitive::U8,
            "u16" => Primitive::U16,
            "u32" => Primitive::U32,
            "u64" => Primitive::U64,
            "f8" => Primitive::F8,
            "f16" => Primitive::F16,
            "f32" => Primitive::F32,
            "f64" => Primitive::F64,
            "Bool" => Primitive::Bool,
            "Char" => Primitive::Char,
            "bit" => Primitive::Bit,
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

    /// Whether this is a member of the **integer** width family (`Int` and the
    /// signed `i8`/`i16`/`i32`/`i64` + unsigned `u8`/`u16`/`u32`/`u64`) — the
    /// class an in-program value-turbofish width conversion stays within (B1,
    /// `plan_values.md` §3b). `Bool` / `Char` are scalar words but not integer
    /// widths (no `::<T>` width conversion), and the `f*` family is disjoint
    /// (a cross int↔float pin is out of scope, kept unchanged). A
    /// family-membership predicate, never a coercion.
    #[must_use]
    pub const fn is_integer(self) -> bool {
        matches!(
            self,
            Primitive::Int
                | Primitive::I8
                | Primitive::I16
                | Primitive::I32
                | Primitive::I64
                | Primitive::U8
                | Primitive::U16
                | Primitive::U32
                | Primitive::U64
        )
    }

    /// Whether a bare **integer** literal may pin to this primitive — the whole
    /// integer width family (B2b, `plan_values.md` §3b) PLUS `bit` (B5): a `0`/`1`
    /// int literal pins to `bit` though `bit` is not an arithmetic integer. So
    /// `21::<u8>` / `20::<i8>` / `1::<bit>` check as their genuine primitive (→ a
    /// genuine `I8`/… / a `bit`-tagged const), not `Ty::Unknown` → `I64`.
    /// Deliberately **decoupled** from [`Self::is_integer`]: `bit` accepts an int
    /// literal but is a distinct scalar value type, not an integer width (no
    /// arithmetic, no `::<T>` int↔int width conversion). Its {0, 1} domain is a
    /// separate check-time gate (E0740), not part of literal admission. `Bool` /
    /// `Char` / the `f*` family reject.
    #[must_use]
    pub const fn accepts_int_literal(self) -> bool {
        self.is_integer() || matches!(self, Primitive::Bit)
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
            Primitive::I8,
            Primitive::I16,
            Primitive::I32,
            Primitive::I64,
            Primitive::U8,
            Primitive::U16,
            Primitive::U32,
            Primitive::U64,
            Primitive::Bool,
            Primitive::Char,
            Primitive::Bit,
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

    /// A4c: the fixed-width scalars are **lowercase-only**. The lowercase
    /// spelling resolves; the old uppercase spelling does **not** (no dual
    /// spellings — a stale `::<f32>` pin now fails loud). `Int` / `Bool` /
    /// `Char` keep their capitalized spelling.
    #[test]
    fn scalar_widths_are_lowercase_only() {
        assert_eq!(Primitive::from_name("f32"), Some(Primitive::F32));
        assert_eq!(Primitive::from_name("u8"), Some(Primitive::U8));
        assert_eq!(Primitive::from_name("i64"), Some(Primitive::I64));
        // The uppercase spellings no longer resolve.
        assert_eq!(Primitive::from_name("F32"), None);
        assert_eq!(Primitive::from_name("U8"), None);
        assert_eq!(Primitive::from_name("I64"), None);
        // The canonical display is the lowercase spelling.
        assert_eq!(Primitive::F32.name(), "f32");
        assert_eq!(Primitive::U8.name(), "u8");
        // `Int` / `Bool` / `Char` stay capitalized.
        assert_eq!(Primitive::from_name("Int"), Some(Primitive::Int));
        assert_eq!(Primitive::from_name("Bool"), Some(Primitive::Bool));
        assert_eq!(Primitive::from_name("Char"), Some(Primitive::Char));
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

    /// B1: the complete integer family (`Int` + signed/unsigned fixed widths)
    /// round-trips its lowercase spelling and reports its natural byte width;
    /// `is_integer` names exactly the integer widths (never `Bool` / `Char` /
    /// the `f*` family), disjoint from `is_float`.
    #[test]
    fn integer_family_widths_and_membership() {
        for (p, name, width) in [
            (Primitive::I8, "i8", 1u64),
            (Primitive::I16, "i16", 2),
            (Primitive::I32, "i32", 4),
            (Primitive::I64, "i64", 8),
            (Primitive::U8, "u8", 1),
            (Primitive::U16, "u16", 2),
            (Primitive::U32, "u32", 4),
            (Primitive::U64, "u64", 8),
        ] {
            assert_eq!(Primitive::from_name(name), Some(p));
            assert_eq!(p.name(), name);
            assert_eq!(p.scalar_width(), width);
            assert!(p.is_integer());
            assert!(!p.is_float());
            // B2b: an integer literal pins to EVERY integer width (the frozen
            // `{Int, I32, I64, U16}` set is widened to the whole family), so
            // `21::<u8>` / `20::<i8>` check as their genuine narrow primitive.
            assert!(p.accepts_int_literal());
        }
        assert!(Primitive::Int.is_integer());
        assert!(Primitive::Int.accepts_int_literal());
        for p in [
            Primitive::Bool,
            Primitive::Char,
            Primitive::Bit,
            Primitive::F8,
            Primitive::F32,
            Primitive::F64,
        ] {
            assert!(!p.is_integer());
        }
    }

    /// B5: `bit` is a lowercase distinct primitive (like `u8`) — it round-trips
    /// its spelling, is a 1-byte word, is NEITHER an integer NOR a float, yet a
    /// `0`/`1` int literal **pins** to it (`accepts_int_literal` is decoupled from
    /// `is_integer`). Uppercase `"Bit"` does not resolve.
    #[test]
    fn bit_is_a_distinct_int_literal_pinning_scalar() {
        assert_eq!(Primitive::from_name("bit"), Some(Primitive::Bit));
        assert_eq!(Primitive::Bit.name(), "bit");
        assert_eq!(Primitive::from_name("Bit"), None);
        assert_eq!(Primitive::Bit.scalar_width(), 1);
        assert!(!Primitive::Bit.is_integer());
        assert!(!Primitive::Bit.is_float());
        // A `bit` accepts a `0`/`1` int literal though it is not an integer —
        // the one primitive where `accepts_int_literal` and `is_integer` diverge.
        assert!(Primitive::Bit.accepts_int_literal());
        assert!(Primitive::Bit.accepts_int_literal() && !Primitive::Bit.is_integer());
    }
}
