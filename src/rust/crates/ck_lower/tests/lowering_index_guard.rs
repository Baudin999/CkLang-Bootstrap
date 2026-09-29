//! Gating golden for the list index guard's UNARMED refusal — the twin of
//! `lowering_loops.rs`'s `while_without_the_bounds_unit_is_an_honest_error`.
//!
//! A list index is guarded against the length (`list_len`, owner ruling
//! 2026-09-29) by a call to the live stdlib's `Bounds::read_past_length`.
//! Without that target ([`ck_lower::BoundsFacts`] unarmed) the guard has
//! nothing to call, so the pass refuses with [`LowerError::IndexUnguarded`]
//! rather than lower a read nothing checks.
//!
//! The fixture builds the typed HIR of `fn at(xs: List<Int, 4>) -> Int
//! { xs[0] }` by hand (the `lowering.rs` style): a list PARAMETER, so the
//! receiver is seeded off its type (`seed_lists`) and the index reaches the
//! guard without a literal to materialize.

use std::sync::Arc;

use ck_hir::{BodyBuilder, ExprKind, Lit, LocalId, Resolution, Symbol};
use ck_span::{BytePos, FileId, Span};
use ck_types::{ConstValue, Ty, TypeckResults};

use ck_lower::layout::{Crossing, FieldSlot, RecordLayout, RecordLayouts, ValueRepr};
use ck_lower::{
    ArenaFacts, BoundsFacts, GenericStamps, ListMethods, LowerError, RaiseFacts, VariantFacts,
    lower_body_full,
};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

/// The fabricated leaf world: `Int` (the {64, signed, int} word) and `Bool`
/// (the 8-bit unsigned truth word), as in `lowering_loops.rs`.
const INT_LEAF: ck_hir::TypeId = ck_hir::TypeId(9001);
const BOOL_LEAF: ck_hir::TypeId = ck_hir::TypeId(9002);
/// The well-known `List` id the pass names the list with.
const LIST: ck_hir::TypeId = ck_hir::TypeId(9003);

fn test_leafs() -> ck_hir::LeafReprs {
    let mut l = ck_hir::LeafReprs::default();
    l.insert(INT_LEAF, ck_hir::LeafRepr::word_int());
    l.insert(BOOL_LEAF, ck_hir::LeafRepr::unsigned_word(8));
    l.set_well_known(Some(BOOL_LEAF), Some(INT_LEAF));
    l
}

fn int() -> Ty {
    Ty::nominal(INT_LEAF, vec![])
}

/// `List<Int, 4>`.
fn list_ty() -> Ty {
    Ty::nominal(
        LIST,
        vec![
            int(),
            Ty::Value {
                name: Symbol(1),
                ty: Box::new(int()),
                value: ConstValue::Int(4),
            },
        ],
    )
}

/// The `List` declaration's flat `(| position, len |)` row, the one
/// `Types.ck` spells and the driver settles.
fn list_layouts() -> RecordLayouts {
    let slot = |name, offset| FieldSlot {
        name: Symbol(name),
        offset,
        repr: ValueRepr::Int,
    };
    let row = RecordLayout {
        fields: vec![slot(2, 0), slot(3, 8)],
        size: 16,
        crossing: Crossing::Flat,
    };
    RecordLayouts::from([(LIST, Arc::new(row))])
}

/// UNARMED (no live `Bounds.ck` in the closure): the index read errors
/// honestly, naming the read `xs[0]`, and never lowers unguarded.
#[test]
fn list_index_without_the_bounds_unit_is_an_honest_error() {
    let src = "fn at(xs: List<Int, 4>) -> Int { xs[0] }";
    let xs = LocalId(0);
    let mut b = BodyBuilder::new();
    let receiver = b.alloc(ExprKind::Ref(Resolution::Local(xs)), span(33, 35));
    let index = b.alloc(ExprKind::Lit(Lit::Int), span(36, 37)); // `0`
    let read = b.alloc(ExprKind::Index { receiver, index }, span(33, 38));
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(read),
        },
        span(31, 40),
    );
    let hir = b.finish(block);
    let mut types = TypeckResults {
        leaf_reprs: test_leafs(),
        ..TypeckResults::default()
    };
    types.locals.insert(xs, list_ty());
    types.types.insert(receiver, list_ty());
    types.types.insert(index, int());
    types.types.insert(read, int());
    types.types.insert(block, int());

    let err = lower_body_full(
        &hir,
        &types,
        src,
        ListMethods::default(),
        &[],
        &VariantFacts::default(),
        &list_layouts(),
        (None, Some(LIST)),
        &GenericStamps::default(),
        &ck_lower::MethodImpls::default(),
        &ck_lower::ConstFacts::default(),
        &RaiseFacts::default(),
        ArenaFacts::default(),
        BoundsFacts::new(),
        &ck_lower::SeatFacts::default(),
        ck_lower::TrailFacts::default(),
    )
    .expect_err("must not lower an unguarded index");
    assert!(
        matches!(err, LowerError::IndexUnguarded(s) if s == span(33, 38)),
        "got {err:?}"
    );
}
