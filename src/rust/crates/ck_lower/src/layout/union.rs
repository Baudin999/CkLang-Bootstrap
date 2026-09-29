//! The **`or`-union tagged frame** (UN1) — the value law for a union whose
//! members come from DIFFERENT families (`Tally or Refusal`, `Int or Refusal`),
//! as against the one law a single `data` union already had.
//!
//! A `data` union is one declaration, so its repr is settled by the
//! declaration: **all-bare** is the immediate P2.3 tag word, **mixed** is the
//! driver-planned tagged record whose frame every variant shares (LC5). Either
//! way a value of it is ONE word, and [`ValueRepr::Variant`] says so.
//!
//! An `or`-union is not a declaration. `Tally or Refusal` names a record and a
//! `data` union's variants in one type, and the two share no discriminant: a
//! `Tally` frame pointer and a `Refusal` tag word are both one word and are
//! indistinguishable at runtime. So the type needs a frame of its own, and it
//! is the SAME frame LC5 gives a mixed union (`arenas.md` — tag + max of
//! cases), applied structurally rather than per declaration:
//!
//! ```text
//! word 0            the MEMBER TAG
//! word 1 .. 1+max   the member's own words, padded to the widest member
//! ```
//!
//! **The tag is the member type's own [`TypeId`]**, never its position in the
//! member list. Positions would make `Refusal::TooManyDecls or Tally` and
//! `Unreadable or NotAFile or TooManyDecls or Tally` disagree about what `0`
//! means, and a nested `if / else if` chain builds exactly that pair of unions
//! — the inner one is an arm of the outer. With an intrinsic tag the widening
//! is a plain frame copy: the tag already says which member is live.
//!
//! Selection is structural (the [`Ty::Tuple`] precedent — a type with no
//! `TypeId` row still crosses a boundary by the frame law), so nothing here is
//! keyed by name and no driver table is consulted.

use std::sync::Arc;

use ck_hir::Symbol;
use ck_types::Ty;

use super::{Crossing, FieldSlot, RecordLayout, TypeShapes, ValueRepr, WORD_BYTES, ty_repr};

/// The tag word's offset in an `or`-union frame — word 0, by the same law
/// LC5's mixed-union frame puts its tag there.
pub const TAG_OFFSET: u32 = 0;

/// The payload area's offset — the word after the tag.
pub const PAYLOAD_OFFSET: u32 = WORD_BYTES;

/// The representation a [`Ty::Union`] takes: [`ValueRepr::Variant`] (one word)
/// when the members are one `data` union's — an all-bare union's P2.3 tag word,
/// or a mixed union's shared frame base — and the [tagged frame](self) when
/// they are not. `None` when the union is outside the frame law: a member with
/// no [`TypeId`] to be a tag, two members sharing one head id (their tags would
/// collide), or a member whose words are not whole `i64` words.
pub(super) fn union_repr(exprs: &impl TypeShapes, members: &[Ty]) -> Option<ValueRepr> {
    let reprs: Vec<Option<ValueRepr>> = members
        .iter()
        .map(|m| ty_repr(exprs, Some(m)))
        .collect::<Vec<_>>();
    if reprs
        .windows(2)
        .all(|w| one_declaration(w[0].as_ref(), w[1].as_ref()))
    {
        return Some(ValueRepr::Variant);
    }
    let mut tags: Vec<i64> = members.iter().map(member_tag).collect::<Option<_>>()?;
    let count = tags.len();
    tags.sort_unstable();
    tags.dedup();
    if tags.len() != count {
        return None; // two members would answer to one tag
    }
    union_frame(&reprs).map(ValueRepr::Record)
}

/// Whether two members classify as belonging to **one `data` declaration**: two
/// bare variants (neither carries a repr of its own — their value IS the P2.3
/// tag word), or two variants of one mixed union (which share ONE layout row,
/// so the `Arc`s are the same allocation — never merely equal, since two
/// records with identical field names and widths plan identical layouts).
fn one_declaration(a: Option<&ValueRepr>, b: Option<&ValueRepr>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(ValueRepr::Record(x)), Some(ValueRepr::Record(y))) => Arc::ptr_eq(x, y),
        _ => false,
    }
}

/// The [tagged frame](self) over a union's member reprs: the tag word, then the
/// widest member's word count. Every slot is one plain `i64` — a member's own
/// words are copied in verbatim, so the frame's crossing shape is word-granular
/// by construction (exactly the mixed-union frame the driver plans).
fn union_frame(reprs: &[Option<ValueRepr>]) -> Option<Arc<RecordLayout>> {
    let mut payload = 0;
    for repr in reprs {
        payload = payload.max(member_words(repr.as_ref())?);
    }
    let words = 1 + payload;
    Some(Arc::new(RecordLayout {
        fields: (0..words)
            .map(|k| FieldSlot {
                // A union frame is matched, never projected by field name —
                // the placeholder the mixed-union frame uses, for one reason.
                name: Symbol(0),
                offset: k * WORD_BYTES,
                repr: ValueRepr::Int,
                ty: None,
            })
            .collect(),
        size: words * WORD_BYTES,
        crossing: Crossing::ByValue,
    }))
}

/// How many payload words one member occupies, or `None` when its words are
/// not whole `i64` words (a sub-word scalar, a float, a byte, a closure) — the
/// union is then honestly inexpressible, never a guessed slot. A member with no
/// repr at all is a **bare variant**: its value is its one P2.3 tag word.
#[must_use]
pub fn member_words(repr: Option<&ValueRepr>) -> Option<u32> {
    match repr {
        None | Some(ValueRepr::Int | ValueRepr::Variant | ValueRepr::Ptr) => Some(1),
        Some(ValueRepr::Flat(layout) | ValueRepr::Record(layout)) => {
            let mut words = 0;
            for slot in &layout.fields {
                words += member_words(Some(&slot.repr))?;
            }
            (layout.size == words * WORD_BYTES).then_some(words)
        }
        Some(ValueRepr::Byte | ValueRepr::Closure | ValueRepr::Scalar(_)) => None,
    }
}

/// One member's tag — its own [`TypeId`], the identity that survives widening
/// (see the module docs). `None` for a structural member (a tuple, `Unit`, an
/// unresolved type): it has no id to be a tag, so the union has no frame.
#[must_use]
pub fn member_tag(ty: &Ty) -> Option<i64> {
    match ty {
        Ty::Nominal { id, .. } => Some(i64::from(id.0)),
        _ => None,
    }
}

/// The member leaves of a type used as an `or`-union arm's asserted type: a
/// union's members, or the type itself. The same flattening
/// `ck_types::match_check` covers an arm with.
#[must_use]
pub fn member_leaves(ty: &Ty) -> Vec<&Ty> {
    match ty {
        Ty::Union(members) => members.iter().collect(),
        other => vec![other],
    }
}
