//! The **static frame layout** law (LC3) — the pass-owned home of every record
//! offset / width / representation decision.
//!
//! A record is a fixed frame: each field at a compile-time-known byte offset,
//! size = the sum of its fields' widths, in declaration/field order — no
//! header, no GC (`docs/impl/memory-model/arenas.md`). Until LC3 this law
//! lived in `ck_codegen/src/record.rs` (`plan_fields` / `value_repr` /
//! `value_width`), re-derived at every emit site; it now lives **here**, in the
//! lowering crate, and is computed once by the pass. The transitional codegen
//! paths that still need a width (the LC4 list tier, the mock-state regions)
//! **import** these helpers — layout knowledge is never duplicated back into
//! the backend.
//!
//! The law is **value-shape first** (manifest typing, byte-compatible with the
//! pre-LC3 codegen): an `Int` literal / integer op is one word, a `String`
//! literal / concatenation the `(ptr, len)` pair, a bare-variant reference its
//! one-word tag, a list value its one buffer-pointer word, and a reference to
//! a local takes the local's known word count. Where the shape alone cannot
//! decide (a local whose width the caller does not track), the LC1 type
//! side-table enriches the answer — never overrides a shape the old codegen
//! decided differently.

use ck_hir::{LocalId, Symbol};
use ck_types::{Primitive, Ty};

use crate::floor_ir::{
    BinOp, Body, BodyBuilder, ConstVal, ExprId, ExprKind, FieldInit, Resolution,
};

/// The byte width of one frame word. Every value word in the static frame
/// layout — an `i64` scalar, a pointer, a `String` handle half — is one
/// 8-byte, 8-byte-aligned machine word (the compiler's only target is x86-64
/// Linux; `ck_codegen`'s pointer type has the same width, so a contiguous
/// layout is also an aligned one).
pub const WORD_BYTES: u32 = 8;

/// The **abstract machine (Cranelift) value type** a scalar lowers to — the
/// `I8`/`I16`/`I32`/`I64`/`F32`/`F64` set, named here (in the backend-free
/// lowering crate) so the CkLang-scalar → machine mapping has ONE home; codegen
/// maps each variant 1:1 to a `cranelift ... types::*` and derives nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClifRepr {
    /// A one-byte integer (`u8`, a `Bool` word).
    I8,
    /// A two-byte integer (`u16`).
    I16,
    /// A four-byte integer (`i32`).
    I32,
    /// An eight-byte integer (`Int` / `i64`).
    I64,
    /// A four-byte IEEE single (the `f8`/`f16`/`f32` lowered repr, A4b).
    F32,
    /// An eight-byte IEEE double (`f64`).
    F64,
}

impl ClifRepr {
    /// The repr's byte footprint in the static frame layout.
    #[must_use]
    pub const fn byte_width(self) -> u32 {
        match self {
            Self::I8 => 1,
            Self::I16 => 2,
            Self::I32 | Self::F32 => 4,
            Self::I64 | Self::F64 => 8,
        }
    }

    /// Whether this repr is one of the IEEE float machine types.
    #[must_use]
    pub const fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }
}

/// The **one scalar-type vocabulary** of the Floor IR — every CkLang scalar
/// repr as a single tag: the integer widths (`Int` + signed `i8`/`i16`/`i32`/
/// `i64` + unsigned `u8`/`u16`/`u32`/`u64`, B1) and the `f*` family
/// (`f8`/`f16`/`f32`/`f64`). This subsumes the old per-family
/// float-width enum; it is the ONE place the CkLang-scalar → machine mapping lives,
/// so the generic [`ScalarOp`](crate::floor_ir::ExprKind::ScalarOp) /
/// [`ScalarConvert`](crate::floor_ir::ExprKind::ScalarConvert) nodes are a pure
/// function of the tag and codegen is a mechanical translator (no per-family
/// node, no per-family emit fn). Each tag knows its machine repr ([`Self::clif`]
/// — the narrow floats collapse to `F32`, A4b), its signedness ([`Self::is_signed`],
/// consulted only for integer comparison), and its float-ness ([`Self::is_float`]).
/// A **distinct manifest type** (`f8 is not f16 is not f32`, `i32 is not i64`,
/// `plan_values.md` §3a) — two tags sharing a machine repr differ only at the
/// type level and convert by identity. Adding a scalar width (the B1 integer
/// tier) is a new tag the one dispatch already handles — zero new nodes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScalarTy {
    /// The default integer — one signed `i64` word.
    Int,
    /// A one-byte signed integer.
    I8,
    /// A two-byte signed integer.
    I16,
    /// A four-byte signed integer.
    I32,
    /// An eight-byte signed integer.
    I64,
    /// The unsigned byte (`u8`).
    U8,
    /// A two-byte unsigned integer (`u16`).
    U16,
    /// A four-byte unsigned integer (`u32`).
    U32,
    /// An eight-byte unsigned integer (`u64`).
    U64,
    /// `f8` — a distinct type, lowered to the `f32` repr (A4b).
    F8,
    /// `f16` — a distinct type, lowered to the `f32` repr (A4b).
    F16,
    /// `f32` — the native 4-byte SSE single (the narrow widths' repr).
    F32,
    /// `f64` — one 8-byte double (A3's primary float width).
    F64,
    /// `Char` — a Unicode scalar value (a code point in the `u32` range), one
    /// 4-byte word over the `I32` machine repr (B3, `plan_values.md` §3c). A
    /// **distinct primitive** (owner 2026-07-09): `'a' : Char` is not `97 : u32`
    /// — Char shares u32's repr but is its own type, offers `==`/`Ord` (unsigned
    /// over the code point) and no arithmetic, and converts to/from `u32`/`Int`
    /// only by the explicit value turbofish.
    Char,
    /// `Bool` — a truth value (`true` / `false`), one 1-byte word over the `I8`
    /// machine repr, its value ∈ {0, 1} (B4, `plan_values.md` §2/§10). A scalar
    /// value type exactly like the others: a Bool literal is one word, it
    /// crosses a `fn` boundary byte-exact, and `==`/`!=` fold to a `Bool`-tagged
    /// unsigned `icmp`. The `bit` type (B5) will share this one-word repr,
    /// distinguished statically. `Bool` has no arithmetic; logical `&&`/`||`/`!`
    /// are the bitwise slice's (B6) short-circuit control-flow concern.
    Bool,
    /// `bit` — a value ∈ {0, 1}, one 1-byte word over the SAME `I8` machine repr
    /// as `Bool`/`u8`, a **distinct** type distinguished statically (B5,
    /// `plan_values.md` §2/§10; owner 2026-07-09 — "a bool is a bit with different
    /// arithmetic"). A `bit` literal is one word carried as a `Bit`-tagged `Int`
    /// const, it crosses a `fn` boundary byte-exact, and `==`/`!=` fold to a
    /// `Bit`-tagged unsigned `icmp`. Bitwise `& | ^ ~ << >>` are the B6 slice; B5
    /// has `==`/`!=` only. Its {0, 1} domain is enforced at check time (E0740).
    Bit,
}

impl ScalarTy {
    /// The scalar type a [`Primitive`] names — the whole scalar primitive family
    /// is now in the tag set (`Char` B3, `Bool` B4 ride it as their own tags).
    /// The one map from the manifest type family to the scalar tag; a primitive
    /// with no scalar tag returns `None` (there are none today, but the total
    /// map keeps the door open for a future non-scalar primitive).
    #[must_use]
    pub const fn from_primitive(p: Primitive) -> Option<Self> {
        Some(match p {
            Primitive::Int => Self::Int,
            Primitive::I8 => Self::I8,
            Primitive::I16 => Self::I16,
            Primitive::I32 => Self::I32,
            Primitive::I64 => Self::I64,
            Primitive::U8 => Self::U8,
            Primitive::U16 => Self::U16,
            Primitive::U32 => Self::U32,
            Primitive::U64 => Self::U64,
            Primitive::F8 => Self::F8,
            Primitive::F16 => Self::F16,
            Primitive::F32 => Self::F32,
            Primitive::F64 => Self::F64,
            Primitive::Char => Self::Char,
            // A `Bool` rides the one-byte `I8` word as its own tag (B4).
            Primitive::Bool => Self::Bool,
            // A `bit` rides the SAME one-byte `I8` word as its own tag (B5),
            // distinct from `Bool` at the type level.
            Primitive::Bit => Self::Bit,
        })
    }

    /// The tag's **machine repr** — the ONE CkLang-scalar → Cranelift mapping.
    /// The narrow floats f8/f16 collapse to `F32` (native SSE, no soft-float,
    /// A4b); two tags with the same repr share a machine type and so convert by
    /// identity (no `fdemote`/`fpromote`, no widen/narrow).
    #[must_use]
    pub const fn clif(self) -> ClifRepr {
        match self {
            Self::Int | Self::I64 | Self::U64 => ClifRepr::I64,
            // A `Char` code point is an unsigned 32-bit value — the `I32` repr it
            // shares with `i32`/`u32` (a distinct type, converting by identity).
            Self::I32 | Self::U32 | Self::Char => ClifRepr::I32,
            Self::I16 | Self::U16 => ClifRepr::I16,
            // A `Bool`/`bit` is a single unsigned byte (value ∈ {0, 1}) — the
            // `I8` repr they share with `u8`/`i8` (each a distinct type,
            // distinguished statically; B5 lands `bit`).
            Self::I8 | Self::U8 | Self::Bool | Self::Bit => ClifRepr::I8,
            Self::F8 | Self::F16 | Self::F32 => ClifRepr::F32,
            Self::F64 => ClifRepr::F64,
        }
    }

    /// The tag's machine-repr byte size — its footprint in a frame and the
    /// `fdemote`/`fpromote` / `sextend`/`ireduce` direction key.
    #[must_use]
    pub const fn byte_width(self) -> u32 {
        self.clif().byte_width()
    }

    /// Whether this is a member of the `f*` float family (its machine repr is a
    /// float type) — the class the generic arithmetic / convert dispatch splits
    /// on (float → `fadd`/…/`fcmp` / `fdemote`; int → `iadd`/…/`icmp`).
    #[must_use]
    pub const fn is_float(self) -> bool {
        self.clif().is_float()
    }

    /// Whether an **integer** tag is signed — selects the signed vs unsigned
    /// Cranelift compare (`slt` vs `ult`) and widen (`sextend` vs `uextend`).
    /// Only meaningful (and only consulted) for the integer class; the float
    /// tags report `false` (their comparison is `fcmp`, never `icmp`), and
    /// `Char` / `Bool` / `Bit` report `false` (a code point, a truth value, and
    /// a bit are unsigned — their compare is `ueq`/`ult`).
    #[must_use]
    pub const fn is_signed(self) -> bool {
        matches!(
            self,
            Self::Int | Self::I8 | Self::I16 | Self::I32 | Self::I64
        )
    }
}

/// A frame value's runtime representation — the word shape it occupies in the
/// static frame layout and the load/store word list it moves as. The LC3
/// [`ExprKind::Load`](crate::floor_ir::ExprKind::Load) primitive carries one,
/// so codegen materializes the load mechanically (no re-derivation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ValueRepr {
    /// An `Int` — one `i64` word.
    Int,
    /// A `String` — the `(ptr, len)` pair, two pointer words.
    Str,
    /// A bare-variant value — its discriminant tag, one `i64` word (P2.3).
    Variant,
    /// A `List` value — one buffer-pointer word (the element buffer itself is
    /// arena-allocated, `ck_codegen::list`).
    ListPtr,
    /// One raw byte (LC4) — the **memory-copy granularity** of the pass-emitted
    /// String-copy loop (`i8`, byte width 1). This is the copy loop's `Load`/
    /// `Store` transfer unit, NOT a typed scalar value: a narrow *integer value*
    /// (a `u8`/`i8`/… at its genuine width) is a [`Scalar`](Self::Scalar) frame
    /// word, exactly like a narrow float — the ONE generic sub-word-scalar law.
    Byte,
    /// A **closure value** (LC7) — the two-word `(fn_ptr, env_ptr)` pair, two
    /// pointer words. The value repr LC8's closure conversion stores a
    /// converted lambda as (and `Supervisor.ck`'s compiled-behavior handle
    /// rides under `FS7a`); its `fn_ptr` half feeds
    /// [`ExprKind::CallIndirect`](crate::floor_ir::ExprKind::CallIndirect).
    Closure,
    /// A **sub-word scalar frame word** (A3/A4b float family + B2b narrow ints)
    /// — one machine word of the named [`ScalarTy`]'s repr, int OR float alike.
    /// Unlike [`Byte`](Self::Byte) (a copy granularity) a scalar CAN be a frame
    /// word (a `let` local, a record field, a list element): a `u8`/`i8` is a
    /// 1-byte slot, a `u16`/`i16` a 2-byte slot, an `i32`/`u32`/`f32` a 4-byte
    /// slot, an `f64` an 8-byte slot (f8/f16/f32 are distinct types over a
    /// lowered f32 repr, A4b; the narrow ints their genuine `I8`/`I16` repr,
    /// B2). ONE generic law: a narrow int and a narrow float ride the same tag.
    Scalar(ScalarTy),
}

impl ValueRepr {
    /// How many load/store values this representation moves as.
    #[must_use]
    pub const fn word_count(self) -> u32 {
        match self {
            Self::Int | Self::Variant | Self::ListPtr | Self::Byte | Self::Scalar(_) => 1,
            Self::Str | Self::Closure => 2,
        }
    }

    /// The representation's byte width — its word count × [`WORD_BYTES`],
    /// except the copy loop's [`Byte`](Self::Byte) (one byte) and a sub-word
    /// [`Scalar`](Self::Scalar) (its [`ScalarTy::byte_width`] — a narrow int or
    /// float at its genuine machine width).
    #[must_use]
    pub const fn byte_width(self) -> u32 {
        match self {
            Self::Byte => 1,
            Self::Scalar(w) => w.byte_width(),
            _ => self.word_count() * WORD_BYTES,
        }
    }
}

/// One planned field slot of a record frame: its name (projections and
/// destructures find it by name **at lowering time**, never at emit time), its
/// byte offset, and its representation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FieldSlot {
    /// The field's interned name.
    pub name: Symbol,
    /// The field's byte offset within the frame.
    pub offset: u32,
    /// The field's word shape.
    pub repr: ValueRepr,
}

/// A record frame's planned layout: its field slots in declaration/field order
/// and the summed byte size.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RecordLayout {
    /// The field slots, in field order (offset = running byte sum).
    pub fields: Vec<FieldSlot>,
    /// The frame's total byte size (Σ field widths).
    pub size: u32,
}

impl RecordLayout {
    /// The slot of the field named `name`, if the layout has one.
    #[must_use]
    pub fn field(&self, name: Symbol) -> Option<&FieldSlot> {
        self.fields.iter().find(|f| f.name == name)
    }
}

/// Read access to a Floor IR expression arena — implemented by the finished
/// [`Body`] (codegen's transitional width lookups) and by the in-progress
/// [`BodyBuilder`] (the pass plans layouts mid-lowering). One classifier serves
/// both, so the shape law has exactly one implementation.
pub trait FloorExprs {
    /// The expression node behind `id`.
    fn kind(&self, id: ExprId) -> &ExprKind;
    /// The recorded (LC1) type of `id`, if any.
    fn recorded_ty(&self, id: ExprId) -> Option<&Ty>;
}

impl FloorExprs for Body {
    fn kind(&self, id: ExprId) -> &ExprKind {
        &self.expr(id).kind
    }

    fn recorded_ty(&self, id: ExprId) -> Option<&Ty> {
        self.type_of(id)
    }
}

impl FloorExprs for BodyBuilder {
    fn kind(&self, id: ExprId) -> &ExprKind {
        &self.expr(id).kind
    }

    fn recorded_ty(&self, id: ExprId) -> Option<&Ty> {
        self.type_of(id)
    }
}

/// The word count a bound local holds, supplied by the caller: the pass tracks
/// widths as it lowers `let`s; codegen reads its `LocalSlots` value lists.
/// `None` when the caller does not know the local (the type side-table then
/// enriches, or the classification honestly fails).
pub type LocalWords<'a> = &'a dyn Fn(LocalId) -> Option<usize>;

/// Classify one Floor value's frame representation by the **value-shape law**
/// (see the module docs), falling back to the LC1 type side-table only for a
/// local reference of unknown width. `None` is an honest "outside the frame
/// law" — the caller errors, never guesses.
#[must_use]
pub fn value_repr(
    exprs: &impl FloorExprs,
    id: ExprId,
    local_words: LocalWords<'_>,
) -> Option<ValueRepr> {
    match exprs.kind(id) {
        // A **float arithmetic** `ScalarOp` yields its tag's float word; a
        // folded scalar immediate (float OR a narrow-int `21::<u8>`, B2b)
        // carries its pinned tag as a sub-word [`ValueRepr::Scalar`] at genuine
        // machine width (a bare `Int` immediate collapses to one `Int` word via
        // [`scalar_repr`]). A float COMPARISON falls through to the `Int` arm
        // below (an `i8` Bool word, exactly like an integer comparison).
        ExprKind::ScalarOp { op, ty, .. } if ty.is_float() && !op.is_comparison() => {
            Some(scalar_repr(*ty))
        }
        ExprKind::Const(ConstVal::Float { ty, .. } | ConstVal::Int { ty, .. }) => {
            Some(scalar_repr(*ty))
        }
        // A **width conversion** (A4 float / B1 int) yields its TARGET tag's
        // scalar word — one generic law: a narrow int (`u8`/`i16`/…) and a
        // narrow float ride the same [`ValueRepr::Scalar`] frame slot at their
        // genuine machine width (B2b), a widen-to-`Int` its one `Int` word.
        ExprKind::ScalarConvert { to, .. } => Some(scalar_repr(*to)),
        // An integer `ScalarOp` (arithmetic keeps `Int` today; a comparison is
        // the `i8` Bool word) is one `Int` word. A `String` literal, a desugared
        // concat result (LC4 `StrValue`), or an untyped transitional `+` (the
        // mock sliver's concat candidate) is the `(ptr, len)` pair.
        ExprKind::ScalarOp { .. } => Some(ValueRepr::Int),
        ExprKind::Const(ConstVal::Str(_))
        | ExprKind::StrValue { .. }
        | ExprKind::BinaryOp { op: BinOp::Add, .. } => Some(ValueRepr::Str),
        ExprKind::Ref(Resolution::Variant(_)) => Some(ValueRepr::Variant),
        // A transitional list node (mock init) and a raw arena block's base
        // pointer (LC4 `Alloc`) are one buffer-pointer word alike.
        ExprKind::List { .. } | ExprKind::Alloc { .. } => Some(ValueRepr::ListPtr),
        // A desugared field projection carries its repr on the node (LC3).
        ExprKind::Load { repr, .. } => Some(*repr),
        ExprKind::Ref(Resolution::Local(local)) => match local_words(*local) {
            Some(1) => Some(ValueRepr::Int),
            Some(2) => Some(ValueRepr::Str),
            _ => ty_repr(exprs.recorded_ty(id)),
        },
        _ => None,
    }
}

/// The [`ValueRepr`] one [`ScalarTy`] frame value takes — the ONE generic
/// sub-word-scalar law (B2b). A **word-width integer** tag (`Int`/`I64`/`U64`,
/// an `I64` repr) is the plain one-word [`ValueRepr::Int`], kept a distinct tag
/// so the many `matches!(_, ValueRepr::Int)` shape checks still fire; every
/// **sub-word** scalar — a narrow int (`u8`/`i8`/`i16`/`i32`/…) OR any float —
/// is a genuine-machine-width [`ValueRepr::Scalar`] frame word. A narrow int and
/// a narrow float ride the identical tag; there is no per-type arm.
const fn scalar_repr(ty: ScalarTy) -> ValueRepr {
    if !ty.is_float() && ty.byte_width() == WORD_BYTES {
        ValueRepr::Int
    } else {
        ValueRepr::Scalar(ty)
    }
}

/// The representation a **checked type** pins, where the value shape alone
/// could not decide: any scalar primitive — an integer (`Int` one word, a narrow
/// width its genuine sub-word scalar), a float, a `Char` (its 4-byte `I32`
/// code-point word, B3), or a `Bool` (its 1-byte `I8` truth word, B4) — via
/// [`scalar_repr`], `String` the pair, a lowered bare-variant union its tag
/// word. Any other type (a record nominal, `Unknown`, …) decides nothing
/// (`ScalarTy::from_primitive` returns `None`).
fn ty_repr(ty: Option<&Ty>) -> Option<ValueRepr> {
    match ty? {
        Ty::Primitive(p) => ScalarTy::from_primitive(*p).map(scalar_repr),
        Ty::String | Ty::EmptyString => Some(ValueRepr::Str),
        Ty::Union(_) => Some(ValueRepr::Variant),
        _ => None,
    }
}

/// The byte width of one value in the static frame layout — a record literal is
/// the sum of its planned fields, every other form its representation's width.
/// This is the list **element stride** (P2.4) and the record field size: one
/// law, one home.
#[must_use]
pub fn value_width(
    exprs: &impl FloorExprs,
    id: ExprId,
    local_words: LocalWords<'_>,
) -> Option<u32> {
    if let ExprKind::Record { fields } = exprs.kind(id) {
        return plan_record_fields(exprs, fields, local_words).map(|l| l.size);
    }
    value_repr(exprs, id, local_words).map(ValueRepr::byte_width)
}

/// Plan a record frame from its field initializers, in field order: each field
/// takes the next contiguous slot (offset = running byte sum of the widths
/// before it). `None` when any field value's representation is outside the
/// frame law — the whole plan fails, never a guessed slot.
#[must_use]
pub fn plan_record_fields(
    exprs: &impl FloorExprs,
    fields: &[FieldInit],
    local_words: LocalWords<'_>,
) -> Option<RecordLayout> {
    let mut slots = Vec::with_capacity(fields.len());
    let mut cursor: u32 = 0;
    for field in fields {
        let repr = value_repr(exprs, field.value, local_words)?;
        slots.push(FieldSlot {
            name: field.name,
            offset: cursor,
            repr,
        });
        cursor += repr.byte_width();
    }
    Some(RecordLayout {
        fields: slots,
        size: cursor,
    })
}
