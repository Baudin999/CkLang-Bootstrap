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
//! The law is **value-shape first** (manifest typing): an `Int` literal /
//! integer op is one word, a bare-variant reference its one-word tag, a raw
//! arena block its one address word, and a reference to a local takes the
//! local's known word count. Where the shape alone cannot decide, the LC1 type
//! side-table enriches the answer.
//!
//! **Aggregates are decided by the DECLARATION, not by a shape arm.** A
//! `newtype`'s value is exactly its declared representation's words held flat
//! ([`ValueRepr::Flat`], `plan_values_02.md` §4a) — which is why `String<n>`
//! and `List<T, n>` are the same two-word `(position, len)` pair here: they
//! spell the same `Types.ck` declaration. There is no `String` arm and no
//! `List` arm to keep in step, because there is no arm — [`ty_repr`] reads the
//! [`Crossing`] the driver resolved off the declaration.

use std::collections::HashMap;
use std::sync::Arc;

use ck_hir::{LeafRepr, LocalId, Symbol, TypeId};
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind, FieldInit, Resolution};

mod exprs;
pub use exprs::FloorExprs;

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
    /// **The one generic scalar law** (`slice_primitives.md` Step 3;
    /// `plan_values_02.md` §4a): a declared leaf's Cranelift form is a pure
    /// function of its `(float, size)` machine attributes — `(false, 1|8)` →
    /// `I8`, `(false, 16)` → `I16`, `(false, 32)` → `I32`, `(false, 64)` →
    /// `I64`, `(true, ≤32)` → `F32` (f8/f16 collapse to the native SSE single,
    /// A4b), `(true, 64)` → `F64`. No type name appears anywhere in the
    /// decision; `signed` selects instructions, never a representation.
    #[must_use]
    pub const fn of_leaf(leaf: LeafRepr) -> Self {
        if leaf.float {
            if leaf.size <= 32 {
                Self::F32
            } else {
                Self::F64
            }
        } else {
            match leaf.size {
                0..=8 => Self::I8,
                9..=16 => Self::I16,
                17..=32 => Self::I32,
                _ => Self::I64,
            }
        }
    }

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

/// A frame value's runtime representation — the word shape it occupies in the
/// static frame layout and the load/store word list it moves as. The LC3
/// [`ExprKind::Load`](crate::floor_ir::ExprKind::Load) primitive carries one,
/// so codegen materializes the load mechanically (no re-derivation).
///
/// Not `Copy`: the [`Record`](Self::Record) / [`Flat`](Self::Flat) variants own
/// an `Arc<RecordLayout>` (the value-type ABI's ordered word sequence, FC-a).
/// Every other variant is a small `Copy`-able tag; clone at the (few) sites that
/// move one by value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ValueRepr {
    /// An `Int` — one `i64` word.
    Int,
    /// A **`newtype`'s declared representation**, held FLAT: the value *is*
    /// these words, in order, with no frame pointer in front of them
    /// (`plan_values_02.md` §4a — "a `newtype` value lowers to exactly its
    /// representation's words"). `String<n>` and `List<T, n>` are both
    /// `= (| position: usize, len: usize |)` in `Types.ck`, so both are this
    /// two-word pair by ONE law read off the declaration; `Geo`'s
    /// `(| lat: f64, lon: f64 |)` is the same law over two float words. The
    /// contrast with [`Record`](Self::Record) is not the word list — it is
    /// *where the words live*: a record value is one base pointer INTO a frame,
    /// a flat value is the words themselves.
    ///
    /// A **scalar**-rep newtype (`newtype Money<c> = i64`) is not here: one
    /// machine word is a [`Scalar`](Self::Scalar) / [`Int`](Self::Int) via
    /// `leaf_reprs`, the same tag its underlying leaf carries.
    Flat(Arc<RecordLayout>),
    /// A bare-variant value — its discriminant tag, one `i64` word (P2.3).
    Variant,
    /// One raw **address** word — an [`Alloc`](crate::floor_ir::ExprKind::Alloc)
    /// block's base, or the transitional mock-region buffer handle. It names no
    /// type: it is the machine's pointer, and the CkLang value that rides over
    /// it (a `List`, a `String`) is the [`Flat`](Self::Flat) descriptor that
    /// carries this address as its `position` half.
    Ptr,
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
    /// — one machine word of the tagged [`LeafRepr`], int OR float alike.
    /// Unlike [`Byte`](Self::Byte) (a copy granularity) a scalar CAN be a frame
    /// word (a `let` local, a record field, a list element): a `u8`/`i8` is a
    /// 1-byte slot, a `u16`/`i16` a 2-byte slot, an `i32`/`u32`/`f32` a 4-byte
    /// slot, an `f64` an 8-byte slot (f8/f16/f32 are distinct types over a
    /// lowered f32 repr, A4b; the narrow ints their genuine `I8`/`I16` repr,
    /// B2). ONE generic law: a narrow int and a narrow float ride the same tag.
    Scalar(LeafRepr),
    /// A **record value type** (FC-a) — the value-type ABI's ordered, fully
    /// flattened word sequence (`plan_values_02.md` §4/§4a). It crosses a `fn`
    /// boundary as its fields' words in order (a scalar field one word, a
    /// `String` field its `(position, len)` pair, a nested record field its own
    /// flattened slots — recursively). Selection is on this shape, never a name.
    Record(Arc<RecordLayout>),
}

impl ValueRepr {
    /// How many load/store values this representation moves as — for a
    /// [`Record`](Self::Record) the flattened total (each field slot's word
    /// count summed; a nested record recurses through its own slots).
    #[must_use]
    pub fn word_count(&self) -> u32 {
        match self {
            Self::Int | Self::Variant | Self::Ptr | Self::Byte | Self::Scalar(_) => 1,
            Self::Closure => 2,
            Self::Flat(layout) | Self::Record(layout) => {
                layout.fields.iter().map(|f| f.repr.word_count()).sum()
            }
        }
    }

    /// The representation's byte width — its word count × [`WORD_BYTES`],
    /// except the copy loop's [`Byte`](Self::Byte) (one byte), a sub-word
    /// [`Scalar`](Self::Scalar) (its [`LeafRepr::byte_width`] — a narrow int or
    /// float at its genuine machine width), and a [`Record`](Self::Record) (its
    /// layout's total flattened byte size).
    #[must_use]
    pub fn byte_width(&self) -> u32 {
        match self {
            Self::Byte => 1,
            Self::Scalar(w) => w.byte_width(),
            Self::Flat(layout) | Self::Record(layout) => layout.size,
            _ => self.word_count() * WORD_BYTES,
        }
    }
}

/// One planned field slot of a record frame: its name (projections and
/// destructures find it by name **at lowering time**, never at emit time), its
/// byte offset, and its representation.
///
/// Not `Copy` since [`ValueRepr`] no longer is (FC-a's record variant); a slot
/// is cloned at the (few) sites that move one out of a borrowed layout.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldSlot {
    /// The field's interned name.
    pub name: Symbol,
    /// The field's byte offset within the frame.
    pub offset: u32,
    /// The field's word shape.
    pub repr: ValueRepr,
}

/// How a value of a planned layout crosses — the three crossing laws, one tag.
/// A layout's word sequence is the same in all three; what differs is whether
/// the VALUE is a pointer to those words or the words themselves, and (for a
/// pointer) whether a parameter re-points or re-flattens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crossing {
    /// A declared **record**'s shared ABI row (FC-a): the value is a frame base
    /// pointer, and a PARAMETER crosses **by reference** — one base word (the
    /// region law, `plan_actor_state.md` §8 step 5).
    ByRef,
    /// A mixed union / narrowed-variant frame (FC-b) or a structural tuple
    /// frame — sealed values with no receiver law. The value is still a frame
    /// base pointer, but a parameter re-flattens to the word sequence.
    ByValue,
    /// A **`newtype`'s declared representation** — no frame pointer at all: the
    /// value IS the word sequence ([`ValueRepr::Flat`]).
    Flat,
}

/// A record frame's planned layout: its field slots in declaration/field order
/// and the summed byte size.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RecordLayout {
    /// The field slots, in field order (offset = running byte sum).
    pub fields: Vec<FieldSlot>,
    /// The frame's total byte size (Σ field widths).
    pub size: u32,
    /// Which of the three crossing laws this layout's values obey.
    pub crossing: Crossing,
}

impl RecordLayout {
    /// The slot of the field named `name`, if the layout has one.
    #[must_use]
    pub fn field(&self, name: Symbol) -> Option<&FieldSlot> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// Whether a PARAMETER of this layout's type crosses by reference — the
    /// declared-record law ([`Crossing::ByRef`]) and nothing else.
    #[must_use]
    pub fn by_ref(&self) -> bool {
        self.crossing == Crossing::ByRef
    }
}

/// The program's value-type ABI table (FC-a): every declared [`TypeId`]'s fully
/// flattened [`RecordLayout`] — the ordered word sequence a value of that type
/// crosses a `fn` boundary as — tagged with which [`Crossing`] law it obeys. A
/// record's row is [`Crossing::ByRef`], a union/tuple frame's
/// [`Crossing::ByValue`], and a **`newtype`'s declared representation**'s
/// [`Crossing::Flat`]. One table, because they are one law over three
/// placements: `String<n>` and `List<T, n>` earn their rows from the same
/// `= (| position: usize, len: usize |)` the `Types.ck` declaration spells, not
/// from any well-known id.
///
/// Built once by the driver from the interner + field types (where the names
/// live), then threaded to the pass and codegen exactly as the
/// [`LeafReprs`](ck_hir::LeafReprs) snapshot is — keyed by `TypeId`, never by
/// name, so both caller and callee agree on one shared layout.
pub type RecordLayouts = HashMap<TypeId, Arc<RecordLayout>>;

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
        ExprKind::ScalarOp { op, ty, .. } if ty.float && !op.is_comparison() => {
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
        // the `i8` Bool word) is one `Int` word. A string literal / desugared
        // concat result has no shape arm: it is a `newtype` value like any
        // other, so it classifies from its recorded type through the one
        // declaration-read [`Crossing::Flat`] law below.
        ExprKind::ScalarOp { .. } => Some(ValueRepr::Int),
        ExprKind::Ref(Resolution::Variant(_)) => Some(ValueRepr::Variant),
        // A composed flat descriptor carries its declared layout on the node.
        ExprKind::FlatValue { layout, .. } => Some(ValueRepr::Flat(Arc::clone(layout))),
        // Every ADDRESS-yielding form is one raw pointer word, whatever comes
        // to live behind it: a frame slot (LC3), an arena block (LC4), a
        // program-global cell (LC10), the transitional mock list node. A SHAPE
        // fact that outranks the recorded type — the newtype ctor's scratch
        // frame is typed `String` yet is an address, not the descriptor.
        ExprKind::List { .. }
        | ExprKind::Alloc { .. }
        | ExprKind::FrameAlloc { .. }
        | ExprKind::CellBase { .. } => Some(ValueRepr::Ptr),
        // A desugared field projection carries its repr on the node (LC3).
        ExprKind::Load { repr, .. } => Some(repr.clone()),
        // A reference to a local. An AGGREGATE-typed local — a record / tuple
        // frame base, or a `newtype`'s flat descriptor — is a word sequence the
        // width count alone cannot recover: a frame base reads as one `Int` and
        // DROPS its trailing words (debt #63), and a descriptor's slots carry
        // per-slot types (`Geo`'s two are floats) a bare count erases. A
        // SUB-WORD scalar local (a `Bool`/`u8`/`i16` binding — its register
        // value is a genuine `I8`/`I16`/`I32`) is equally unrecoverable from a
        // bare width count: `Some(1) → Int` read a one-byte truth word as an
        // 8-byte slot, so a record field initialized from a `Bool` local
        // planned the wrong layout and every later field read the wrong
        // offset (probed 2026-08-15, cell
        // `bool_local_as_record_field_init_keeps_the_layout`). Classify an
        // aggregate OR sub-word scalar from its recorded type FIRST; a plain
        // word-int local keeps the width-count law (`ty_repr` collapses a
        // full-word int to the same `Int`), which needs no type side-table.
        ExprKind::Ref(Resolution::Local(local)) => {
            if let Some(repr @ (ValueRepr::Record(_) | ValueRepr::Flat(_) | ValueRepr::Scalar(_))) =
                ty_repr(exprs, exprs.recorded_ty(id))
            {
                return Some(repr);
            }
            match local_words(*local) {
                Some(1) => Some(ValueRepr::Int),
                _ => ty_repr(exprs, exprs.recorded_ty(id)),
            }
        }
        // Any shape-less node (a `Call`, a transitional `Record` literal, a
        // record-typed projection) classifies from its recorded type — the LC1
        // side-table is total over the type-checked grammar, so a record- or
        // scalar-returning form gets a repr instead of an honest `None`. This is
        // the totality fallback (root cause A): selection stays on the recorded
        // `TypeId`'s shape (a leaf's repr, a record's layout), never a name.
        _ => ty_repr(exprs, exprs.recorded_ty(id)),
    }
}

/// The [`ValueRepr`] one [`LeafRepr`]-tagged frame value takes — the ONE
/// generic sub-word-scalar law (B2b). A **word-width integer** repr
/// (`i64`/`u64`, an `I64` word) is the plain one-word [`ValueRepr::Int`], kept
/// a distinct tag so the many `matches!(_, ValueRepr::Int)` shape checks still
/// fire; every **sub-word** scalar — a narrow int (`u8`/`i8`/`i16`/`i32`/…) OR
/// any float — is a genuine-machine-width [`ValueRepr::Scalar`] frame word. A
/// narrow int and a narrow float ride the identical tag; there is no per-type
/// arm. `pub` so the driver's record-ABI resolver (FC-a) reprs a record's
/// scalar leaf fields by the exact same law the pass uses for a constructed
/// literal — one home for the scalar → repr mapping, so the two layouts are
/// byte-identical and a record crosses a `fn` boundary self-consistently.
#[must_use]
pub const fn scalar_repr(ty: LeafRepr) -> ValueRepr {
    if !ty.float && ty.byte_width() == WORD_BYTES {
        ValueRepr::Int
    } else {
        ValueRepr::Scalar(ty)
    }
}

/// The representation a **checked type** pins, where the value shape alone
/// could not decide: a declared **scalar leaf** nominal — an integer (`i64`
/// one word, a narrow width its genuine sub-word scalar), a float, `Char`
/// (its 4-byte `I32` code-point word, B3), `Bool` (its 1-byte `I8` truth
/// word, B4) — via its repr + [`scalar_repr`]; `String` the pair; a lowered
/// bare-variant union its tag word. Any other type (a record nominal,
/// `Unknown`, …) decides nothing.
fn ty_repr(exprs: &impl FloorExprs, ty: Option<&Ty>) -> Option<ValueRepr> {
    let ty = ty?;
    // A **`newtype`'s declared representation**, held flat — checked first
    // because a `newtype` is a generic nominal (`String<size>`, `List<T, size>`)
    // and would otherwise fall through the scalar / record arms below. The row
    // is read off the `Types.ck` declaration, so `String` and `List` classify
    // identically for the identical reason: they spell the identical
    // `= (| position: usize, len: usize |)`. No well-known id, no name.
    if let Ty::Nominal { id, .. } = ty
        && let Some(layout) = exprs.record_layout(*id)
        && layout.crossing == Crossing::Flat
    {
        return Some(ValueRepr::Flat(layout));
    }
    match ty {
        // A **scalar leaf** — a declared machine leaf OR a scalar-rep `newtype`
        // (`newtype Money<c> = i64` registers its own id in `leaf_reprs`) —
        // classifies by its repr REGARDLESS of type arguments: a value/tag
        // parameter (`Money<USD>` vs `Money<EUR>`) is compile-time only and never
        // changes the one machine word. Checked before the `args.is_empty()`
        // record arm so a tag-parameterized scalar newtype is not misread as
        // shapeless.
        Ty::Nominal { id, .. } if exprs.leaf(*id).is_some() => exprs.leaf(*id).map(scalar_repr),
        // A record nominal (no scalar leaf) classifies by its shared ABI layout
        // row (FC-a) — the flattened word sequence a record value occupies inline
        // / crosses a boundary as, keyed by `TypeId`. Type arguments are ignored:
        // a row exists only for a record whose fields are all concrete (the
        // phantom-parameter law — `ActorRef<T> = { id }`), so the head id alone
        // selects the one shape; a genuinely generic record has no row.
        Ty::Nominal { id, .. } => exprs.record_layout(*id).map(ValueRepr::Record),
        Ty::Union(_) => Some(ValueRepr::Variant),
        // A `Tuple` is an **unnamed record over its ordered components** (the
        // tuple discipline, `plan_values_02.md` §2a): the SAME positional frame
        // law records lower by, with the components standing in for declared
        // fields. A named tuple `(| a: T, b: U |)` lifts distinctly
        // (`Ty::NamedTuple`, T-3) but shares this layout — labels are naming,
        // layout is positional — so both spellings classify through one
        // `plan_tuple`, the named one projecting its component types.
        // A positional tuple names every slot with the never-read placeholder
        // `Symbol(0)` (addressed positionally); a NAMED tuple carries its labels
        // onto the slots so `v.name` projects by the SAME `layout.field(name)`
        // law a record uses (`plan_values_02.md` §2a — labels survive to
        // lowering). Layout is positional either way; only the slot NAME differs.
        Ty::Tuple(components) => {
            plan_tuple(exprs, components.iter().map(|c| (Symbol(0), c))).map(ValueRepr::Record)
        }
        Ty::NamedTuple(components) => {
            plan_tuple(exprs, components.iter().map(|(n, c)| (*n, c))).map(ValueRepr::Record)
        }
        _ => None,
    }
}

/// Plan a **tuple**'s frame layout as the positional spelling of the record-field
/// law ([`plan_record_fields`]): each component takes the next contiguous slot
/// (offset = the running byte sum before it), its representation resolved by the
/// same [`ty_repr`] the record fields use — a scalar its width, a `String` the
/// pair, a nested record / tuple its own flattened slots (recurse). `None` when
/// any component is outside the value law. Each component arrives paired with
/// its slot NAME: a positional [`Ty::Tuple`] passes the never-read placeholder
/// `Symbol(0)` (addressed positionally, the `union_frame` convention), a named
/// [`Ty::NamedTuple`] passes its label so `v.name` projects by name — one law,
/// two spellings (`plan_values_02.md` §2a). Layout is positional regardless.
fn plan_tuple<'t>(
    exprs: &impl FloorExprs,
    components: impl Iterator<Item = (Symbol, &'t Ty)>,
) -> Option<Arc<RecordLayout>> {
    let mut fields = Vec::new();
    let mut cursor: u32 = 0;
    for (name, comp) in components {
        let repr = ty_repr(exprs, Some(comp))?;
        let width = repr.byte_width();
        fields.push(FieldSlot {
            name,
            offset: cursor,
            repr,
        });
        cursor += width;
    }
    Some(Arc::new(RecordLayout {
        fields,
        size: cursor,
        crossing: Crossing::ByValue,
    }))
}

/// The [`ValueRepr`] a **checked type** pins, exposed for the backend's boundary
/// resolver ([`crate::layout::value_repr`]'s type-side twin, keyed on the settled
/// snapshots a [`FloorExprs`] carries). Codegen's record-ABI path consults this
/// to classify a structural [`Ty::Tuple`] — which has no `TypeId` row in the
/// baked `RecordLayouts` table — by the same positional law the pass uses, so a
/// tuple crosses a `fn` boundary self-consistently. Records / unions keep their
/// `TypeId`-keyed table lookup; this only reaches the tuple (and scalar/string)
/// shapes the type carries inline.
#[must_use]
pub fn value_repr_of_ty(exprs: &impl FloorExprs, ty: &Ty) -> Option<ValueRepr> {
    ty_repr(exprs, Some(ty))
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
    value_repr(exprs, id, local_words).map(|r| r.byte_width())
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
        let width = repr.byte_width();
        slots.push(FieldSlot {
            name: field.name,
            offset: cursor,
            repr,
        });
        cursor += width;
    }
    Some(RecordLayout {
        fields: slots,
        size: cursor,
        crossing: Crossing::ByValue,
    })
}
