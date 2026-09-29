//! UN1 — the `or`-union tagged frame's LAW, pinned over the two settled
//! snapshots alone ([`Snapshots`]). Split out of `union.rs` for the R3 file cap.
//!
//! Three claims, and they are the whole discriminator: a union whose members
//! all classify the same way is ONE `data` declaration and keeps its one word;
//! a union across families takes the tag + max-of-cases frame; and a member
//! whose words are not whole `i64` words takes the union out of the frame law.

use std::sync::Arc;

use ck_hir::{LeafRepr, LeafReprs, Symbol, TypeId};
use ck_types::Ty;

use super::{
    Crossing, FieldSlot, RecordLayout, RecordLayouts, Snapshots, ValueRepr, WORD_BYTES,
    union::union_repr,
};

/// A record row of `words` `Int` slots, keyed under `id`.
fn record_row(id: u32, words: u32) -> (TypeId, Arc<RecordLayout>) {
    let fields = (0..words)
        .map(|k| FieldSlot {
            name: Symbol(k),
            offset: k * WORD_BYTES,
            repr: ValueRepr::Int,
            ty: None,
        })
        .collect();
    (
        TypeId(id),
        Arc::new(RecordLayout {
            fields,
            size: words * WORD_BYTES,
            crossing: Crossing::ByRef,
        }),
    )
}

fn nominal(id: u32) -> Ty {
    Ty::nominal(TypeId(id), vec![])
}

/// Every member classifies the same way — here, no member carries a repr of its
/// own, which is exactly an ALL-BARE `data` union's variants. Its value stays
/// the one P2.3 tag word, as it was before UN1.
#[test]
fn one_all_bare_data_union_keeps_its_tag_word() {
    let leafs = LeafReprs::default();
    let layouts = RecordLayouts::new();
    let shapes = Snapshots::new(&leafs, &layouts);
    let members = [nominal(1), nominal(2), nominal(3)];
    assert_eq!(union_repr(&shapes, &members), Some(ValueRepr::Variant));
}

/// Every member points at ONE shared frame allocation — a MIXED `data` union's
/// variants, which all carry the same `RecordLayouts` row. Its value is that
/// frame's base: one word, not a second frame wrapped around it.
#[test]
fn one_mixed_data_union_keeps_its_frame_base() {
    let leafs = LeafReprs::default();
    let mut layouts = RecordLayouts::new();
    let (_, shared) = record_row(1, 2);
    layouts.insert(TypeId(1), Arc::clone(&shared));
    layouts.insert(TypeId(2), Arc::clone(&shared));
    let shapes = Snapshots::new(&leafs, &layouts);
    let members = [nominal(1), nominal(2)];
    assert_eq!(union_repr(&shapes, &members), Some(ValueRepr::Variant));
}

/// A union ACROSS families — a two-word record and a bare variant — takes the
/// tagged frame: the tag word, then the widest member's words (`arenas.md`'s
/// max-of-cases). The bare variant contributes ONE word (its P2.3 tag), so the
/// frame is 1 + 2 words even though one member needs only 1 + 1.
#[test]
fn a_union_across_families_takes_the_tagged_frame() {
    let leafs = LeafReprs::default();
    let mut layouts = RecordLayouts::new();
    let (id, row) = record_row(1, 2);
    layouts.insert(id, row);
    let shapes = Snapshots::new(&leafs, &layouts);
    let members = [nominal(1), nominal(2)];
    let Some(ValueRepr::Record(frame)) = union_repr(&shapes, &members) else {
        panic!("a union across families has a tagged frame");
    };
    assert_eq!(frame.size, 3 * WORD_BYTES, "tag word + max of cases");
    assert_eq!(
        frame.crossing,
        Crossing::ByValue,
        "a sealed value, no receiver"
    );
    assert!(
        frame.fields.iter().all(|f| f.repr == ValueRepr::Int),
        "every crossing word is one plain i64"
    );
}

/// A member whose words are not whole `i64` words — a sub-word scalar — has no
/// place in a word-granular frame, so the union is honestly inexpressible
/// rather than given a guessed slot.
#[test]
fn a_sub_word_member_takes_the_union_out_of_the_frame_law() {
    let mut leafs = LeafReprs::default();
    leafs.insert(TypeId(2), LeafRepr::unsigned_word(8));
    let mut layouts = RecordLayouts::new();
    let (id, row) = record_row(1, 2);
    layouts.insert(id, row);
    let shapes = Snapshots::new(&leafs, &layouts);
    let members = [nominal(1), nominal(2)];
    assert_eq!(union_repr(&shapes, &members), None);
}
