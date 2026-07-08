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

/// A frame value's runtime representation — the word shape it occupies in the
/// static frame layout and the load/store word list it moves as. The LC3
/// [`ExprKind::Load`](crate::floor_ir::ExprKind::Load) primitive carries one,
/// so codegen materializes the load mechanically (no re-derivation).
///
// A3: the `f*` scalar-word repr kind (`plan_values.md` §3a/§10 A1→A3) is NOT
// added here yet — nothing produces a float word until float literals lower
// (A3), so a float `ValueRepr` variant would be unreachable dead code today.
// A1 lands only the `Primitive` type family; A3 owns wiring the float repr and
// generalizing this catalog toward a width-driven scalar vocabulary. Until
// then a float `Ty` routes to the same honest `None` path `F64` already takes
// in [`ty_repr`].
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
    /// One raw byte (LC4) — the load/store granularity of the pass-emitted
    /// String-copy loop (`i8`, byte width 1). **Never a frame word**: the pass
    /// plans no record field or list element from a byte value; it exists
    /// only on the copy loop's `Load`/`Store` nodes.
    Byte,
    /// A **closure value** (LC7) — the two-word `(fn_ptr, env_ptr)` pair, two
    /// pointer words. The value repr LC8's closure conversion stores a
    /// converted lambda as (and `Supervisor.ck`'s compiled-behavior handle
    /// rides under `FS7a`); its `fn_ptr` half feeds
    /// [`ExprKind::CallIndirect`](crate::floor_ir::ExprKind::CallIndirect).
    Closure,
}

impl ValueRepr {
    /// How many load/store values this representation moves as.
    #[must_use]
    pub const fn word_count(self) -> u32 {
        match self {
            Self::Int | Self::Variant | Self::ListPtr | Self::Byte => 1,
            Self::Str | Self::Closure => 2,
        }
    }

    /// The representation's byte width — its word count × [`WORD_BYTES`],
    /// except the copy loop's [`Byte`](Self::Byte), which is one byte.
    #[must_use]
    pub const fn byte_width(self) -> u32 {
        match self {
            Self::Byte => 1,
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
        // An `Int` immediate / integer op is one word; a `String` literal, a
        // desugared concat result (LC4 `StrValue`), or an untyped transitional
        // `+` (the mock sliver's String-concat candidate) is the pair.
        ExprKind::Const(ConstVal::Int(_)) | ExprKind::IntOp { .. } => Some(ValueRepr::Int),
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

/// The representation a **checked type** pins, where the value shape alone
/// could not decide: `Int` one word, `String` the pair, a lowered bare-variant
/// union its tag word. Any other type (a record nominal, `Unknown`, …) decides
/// nothing.
fn ty_repr(ty: Option<&Ty>) -> Option<ValueRepr> {
    match ty? {
        Ty::Primitive(Primitive::Int | Primitive::I64) => Some(ValueRepr::Int),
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
