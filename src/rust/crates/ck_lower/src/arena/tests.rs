//! Exact-byte tests for the FS5.1 body-allocation analysis
//! ([`frame_alloc_footprint`]). Each test hand-builds a Floor IR body with a
//! populated type side-table (so sizes are exact) or a deliberately *empty* one
//! (so the honest untyped-allocation path is exercised), and pins the frame
//! footprint to the byte.

use std::collections::HashMap;

use ck_hir::{Symbol, TypeId};
use ck_span::{BytePos, FileId, Span};
use ck_types::{ConstValue, Ty, TypeLayout, UnboundedReason};

use super::frame_alloc_footprint;
use crate::floor_ir::{
    BinOp, Body, BodyBuilder, ConstVal, ExprId, ExprKind, FieldInit, Terminator,
};

// ---- fake type-layout (mirrors the ck_types arena_size test style) --------

const LIST: u32 = 100;
/// The well-known `String` / `EmptyString` ids the fake layout + body-builders
/// recognize (values V4 — the two-word handle, keyed by id never by name).
const STRING: u32 = 110;
const EMPTY_STRING: u32 = 111;

#[derive(Default)]
struct FakeLayout {
    records: HashMap<u32, Vec<(String, Ty)>>,
    names: HashMap<u32, String>,
}

impl FakeLayout {
    fn new() -> Self {
        Self::default()
    }
    fn record(mut self, id: u32, fields: &[(&str, Ty)]) -> Self {
        let fields = fields
            .iter()
            .map(|(n, t)| ((*n).to_owned(), t.clone()))
            .collect();
        self.records.insert(id, fields);
        self.names.entry(id).or_insert_with(|| format!("R{id}"));
        self
    }
}

impl TypeLayout for FakeLayout {
    fn is_list(&self, id: TypeId) -> bool {
        id.0 == LIST
    }
    fn variant_arity(&self, _id: TypeId) -> Option<usize> {
        None
    }
    fn variant_payload(&self, _id: TypeId, _args: &[Ty]) -> Vec<Ty> {
        Vec::new()
    }
    fn record_fields(&self, id: TypeId) -> Vec<(String, Ty)> {
        self.records.get(&id.0).cloned().unwrap_or_default()
    }
    fn is_record(&self, id: TypeId) -> bool {
        self.records.contains_key(&id.0)
    }
    fn leaf_width(&self, id: TypeId) -> Option<u64> {
        (id.0 == INT_LEAF).then_some(8)
    }
    fn type_name(&self, id: TypeId) -> String {
        self.names
            .get(&id.0)
            .cloned()
            .unwrap_or_else(|| format!("T{}", id.0))
    }
    fn is_string(&self, id: TypeId) -> bool {
        id.0 == STRING
    }
    fn is_empty_string(&self, id: TypeId) -> bool {
        id.0 == EMPTY_STRING
    }
}

// ---- Ty / span helpers ----------------------------------------------------

fn span() -> Span {
    Span::new(FileId(0), BytePos(0), BytePos(0))
}
/// A fabricated int-leaf nominal (arena sizing reads the layout's leaf hook,
/// so the fake layout registers the width below).
const INT_LEAF: u32 = 9001;
fn int() -> Ty {
    nom(INT_LEAF, vec![])
}
fn nom(id: u32, args: Vec<Ty>) -> Ty {
    Ty::Nominal {
        id: TypeId(id),
        args,
    }
}
/// The well-known `String<N>` / `EmptyString` nominals (values V4 — the id is
/// what the layout + body recognize; the `size` arg is incidental to sizing).
fn str_nom() -> Ty {
    nom(STRING, vec![])
}
fn empty_nom() -> Ty {
    nom(EMPTY_STRING, vec![])
}
/// A `BodyBuilder` with the well-known `String`/`EmptyString` ids set, so the
/// concat-allocation analysis (which reads `body.string_ids()`) recognizes a
/// `String`-typed `+`.
fn str_builder() -> BodyBuilder {
    let mut b = BodyBuilder::new(span());
    b.set_string_ids((Some(TypeId(STRING)), Some(TypeId(EMPTY_STRING))));
    b
}
fn list_ty(elem: Ty, n: u64) -> Ty {
    nom(
        LIST,
        vec![
            elem,
            Ty::Value {
                name: Symbol(0),
                ty: Box::new(int()),
                value: ConstValue::Int(n),
            },
        ],
    )
}

// ---- body builders --------------------------------------------------------

/// A body whose entry block returns one node of `kind`, with `ty` recorded for
/// it (when `Some`). Returns the finished body. (The footprint walk iterates
/// the expression arena — the block structure only has to be well-formed.)
fn body_with(kind: ExprKind, ty: Option<Ty>) -> Body {
    let mut b = BodyBuilder::new(span());
    let node = b.alloc(kind, span());
    if let Some(ty) = ty {
        b.record_type(node, ty);
    }
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(node)));
    b.finish()
}

/// A `String`-literal constant node (decoded bytes on the node since LC2).
fn str_const() -> ExprKind {
    ExprKind::Const(ConstVal::Str("s".into()))
}

/// An empty record-construction node (`R {}` shape — no field inits needed to
/// exercise the footprint, which reads the node's recorded type, not its fields).
fn record_node() -> ExprKind {
    ExprKind::Record { fields: vec![] }
}
/// A record node with one field init (present only to prove the walk still sizes
/// off the recorded type, not off the child value nodes).
fn record_node_with_field(value: ExprId) -> ExprKind {
    ExprKind::Record {
        fields: vec![FieldInit {
            name: Symbol(0),
            value,
        }],
    }
}
fn list_node() -> ExprKind {
    ExprKind::List { elements: vec![] }
}
fn add_node(lhs: ExprId, rhs: ExprId) -> ExprKind {
    ExprKind::BinaryOp {
        op: BinOp::Add,
        lhs,
        rhs,
    }
}

// ---- allocating: records --------------------------------------------------

#[test]
fn record_alloc_is_its_type_size() {
    // A fn that allocates a { x: Int, y: Int } record → 16 bytes.
    let layout = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let body = body_with(record_node(), Some(nom(1, vec![])));
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 16);
    assert!(f.is_bounded());
}

#[test]
fn empty_record_alloc_is_zero() {
    let layout = FakeLayout::new().record(1, &[]);
    let body = body_with(record_node(), Some(nom(1, vec![])));
    assert_eq!(frame_alloc_footprint(&body, &layout).bounded_bytes, 0);
}

#[test]
fn record_alloc_with_string_field_is_bounded_part_plus_unbounded() {
    let layout = FakeLayout::new().record(1, &[("id", int()), ("name", str_nom())]);
    let body = body_with(record_node(), Some(nom(1, vec![])));
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 24, "8 (Int) + 16 (String handle)");
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::StringContent);
}

// ---- allocating: lists ----------------------------------------------------

#[test]
fn list_alloc_is_header_plus_stride() {
    // List<Int, 4> → handle (8) + 4 * 8.
    let layout = FakeLayout::new();
    let body = body_with(list_node(), Some(list_ty(int(), 4)));
    assert_eq!(
        frame_alloc_footprint(&body, &layout).bounded_bytes,
        8 + 4 * 8
    );
}

#[test]
fn list_alloc_of_records_uses_record_stride() {
    // List<{x,y}, 3> → 8 + 3 * 16.
    let layout = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let body = body_with(list_node(), Some(list_ty(nom(1, vec![]), 3)));
    assert_eq!(
        frame_alloc_footprint(&body, &layout).bounded_bytes,
        8 + 3 * 16
    );
}

#[test]
fn list_alloc_of_int_n0_is_handle_only() {
    let layout = FakeLayout::new();
    let body = body_with(list_node(), Some(list_ty(int(), 0)));
    assert_eq!(frame_alloc_footprint(&body, &layout).bounded_bytes, 8);
}

// ---- allocating: String concat -------------------------------------------

#[test]
fn string_concat_reports_handle_and_unbounded_content() {
    // A fn with a `String` `+` → the 16-byte handle counted, content unbounded.
    let layout = FakeLayout::new();
    let mut b = str_builder();
    let l = b.alloc(str_const(), span());
    let r = b.alloc(str_const(), span());
    let add = b.alloc(add_node(l, r), span());
    b.record_type(add, str_nom());
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(add)));
    let body = b.finish();
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 16, "the fresh (ptr, len) handle");
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::StringContent);
    assert!(!f.is_bounded());
}

#[test]
fn empty_string_concat_is_fully_bounded() {
    // A `+` typed `EmptyString` (statically empty) allocates a fixed handle only.
    let layout = FakeLayout::new();
    let mut b = str_builder();
    let l = b.alloc(str_const(), span());
    let r = b.alloc(str_const(), span());
    let add = b.alloc(add_node(l, r), span());
    b.record_type(add, empty_nom());
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(add)));
    let body = b.finish();
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 16);
    assert!(f.is_bounded());
}

#[test]
fn int_add_is_not_an_allocation() {
    // A `+` typed `Int` is an `iadd`, not an arena allocation → 0 bytes. (The
    // pass folds a typed-Int `+` to the primitive `ScalarOp`, but the transitional
    // `BinaryOp` arm must stay honest for a typed non-String `+` too.)
    let layout = FakeLayout::new();
    let mut b = BodyBuilder::new(span());
    let l = b.alloc(ExprKind::Const(ConstVal::int_word(2)), span());
    let r = b.alloc(ExprKind::Const(ConstVal::int_word(3)), span());
    let add = b.alloc(add_node(l, r), span());
    b.record_type(add, int());
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(add)));
    let body = b.finish();
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 0);
    assert!(f.is_bounded());
}

// ---- allocating: nothing --------------------------------------------------

#[test]
fn a_fn_allocating_nothing_is_zero() {
    // Just a literal constant: no arena allocation.
    let layout = FakeLayout::new();
    let body = body_with(str_const(), None);
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 0);
    assert!(f.is_bounded());
}

#[test]
fn string_literal_does_not_allocate() {
    // A bare `String` literal lives in .rodata, never the arena → 0 bytes.
    let layout = FakeLayout::new();
    let body = body_with(str_const(), Some(str_nom()));
    assert_eq!(frame_alloc_footprint(&body, &layout).bounded_bytes, 0);
}

// ---- multiple allocations sum --------------------------------------------

#[test]
fn multiple_allocations_sum_in_one_frame() {
    // A record (16) + a list<Int,2> (8 + 16) in the same body → 40.
    let layout = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let mut b = BodyBuilder::new(span());
    let rec = b.alloc(record_node(), span());
    b.record_type(rec, nom(1, vec![]));
    let lst = b.alloc(list_node(), span());
    b.record_type(lst, list_ty(int(), 2));
    let entry = b.entry();
    b.push_stmt(
        entry,
        crate::floor_ir::Stmt {
            kind: crate::floor_ir::StmtKind::Expr(rec),
            span: span(),
        },
    );
    b.terminate(entry, Terminator::Return(Some(lst)));
    let body = b.finish();
    assert_eq!(
        frame_alloc_footprint(&body, &layout).bounded_bytes,
        16 + 8 + 2 * 8
    );
}

#[test]
fn nested_record_field_value_is_not_double_counted() {
    // A record whose field init is itself a value expr: only the record node is
    // an allocation; the child value node (a literal) is not.
    let layout = FakeLayout::new().record(1, &[("x", int())]);
    let mut b = BodyBuilder::new(span());
    let lit = b.alloc(ExprKind::Const(ConstVal::int_word(1)), span());
    let rec = b.alloc(record_node_with_field(lit), span());
    b.record_type(rec, nom(1, vec![]));
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(rec)));
    let body = b.finish();
    assert_eq!(frame_alloc_footprint(&body, &layout).bounded_bytes, 8);
}

// ---- allocating: FrameAlloc (LC3 — the desugared record placement) ---------

#[test]
fn frame_alloc_counts_exactly_like_the_record_it_desugared_from() {
    // The pass stamps the record's checked type onto the `FrameAlloc` node, so
    // the footprint is byte-identical to the pre-LC3 `Record`-node counting —
    // the compatibility law the LC3 slice keeps.
    let layout = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let body = body_with(ExprKind::FrameAlloc { size: 16 }, Some(nom(1, vec![])));
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 16);
    assert!(f.is_bounded());
}

// ---- allocating: Alloc (LC4 — the desugared list / concat arena leaf) ------

/// An `Alloc` node with a constant size operand, `ty` recorded when `Some`.
fn alloc_body(ty: Option<Ty>) -> Body {
    let mut b = BodyBuilder::new(span());
    let size = b.alloc(ExprKind::Const(ConstVal::int_word(9)), span());
    let node = b.alloc(ExprKind::Alloc { size }, span());
    if let Some(ty) = ty {
        b.record_type(node, ty);
    }
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(node)));
    b.finish()
}

#[test]
fn string_typed_alloc_counts_like_the_concat_it_desugared_from() {
    // The LC4 concat desugaring stamps `String` on its `Alloc`, so the
    // footprint is byte-identical to the pre-LC4 `BinaryOp` counting: the
    // 16-byte handle bounded, the content honestly unbounded.
    let layout = FakeLayout::new();
    let f = frame_alloc_footprint(&alloc_body(Some(str_nom())), &layout);
    assert_eq!(f.bounded_bytes, 16, "the fresh (ptr, len) handle");
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::StringContent);
}

#[test]
fn list_typed_alloc_counts_like_the_list_it_desugared_from() {
    // The LC4 list desugaring stamps the list's checked type on its `Alloc`:
    // List<Int, 4> → handle (8) + 4 * 8, exactly the pre-LC4 `List` counting.
    let layout = FakeLayout::new();
    let f = frame_alloc_footprint(&alloc_body(Some(list_ty(int(), 4))), &layout);
    assert_eq!(f.bounded_bytes, 8 + 4 * 8);
    assert!(f.is_bounded());
}

#[test]
fn untyped_alloc_is_reported_unbounded() {
    // An `Alloc` desugared inside an untyped body (a list in the mock sliver)
    // is an honest untyped allocation — never sized from the node's operand.
    let layout = FakeLayout::new();
    let f = frame_alloc_footprint(&alloc_body(None), &layout);
    assert_eq!(f.bounded_bytes, 0);
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::UntypedAllocation);
}

// ---- honesty: untyped allocations (empty TypeckResults, the run path) ------

#[test]
fn untyped_record_alloc_is_reported_unbounded() {
    let layout = FakeLayout::new();
    let body = body_with(record_node(), None);
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 0);
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::UntypedAllocation);
}

#[test]
fn untyped_frame_alloc_is_reported_unbounded() {
    // A `FrameAlloc` desugared inside an untyped body (the mock sliver) is an
    // honest untyped allocation — the size is never guessed from the node.
    let layout = FakeLayout::new();
    let body = body_with(ExprKind::FrameAlloc { size: 16 }, None);
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::UntypedAllocation);
}

#[test]
fn untyped_list_alloc_is_reported_unbounded() {
    let layout = FakeLayout::new();
    let body = body_with(list_node(), None);
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::UntypedAllocation);
}

#[test]
fn untyped_concat_is_reported_unbounded() {
    // The mock-sliver shape: a `+` with no recorded type is a candidate String
    // concat → honestly unbounded, never a fabricated number.
    let layout = FakeLayout::new();
    let mut b = BodyBuilder::new(span());
    let l = b.alloc(str_const(), span());
    let r = b.alloc(ExprKind::Ref(dummy_local()), span());
    let add = b.alloc(add_node(l, r), span());
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(add)));
    let body = b.finish();
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 0);
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::UntypedAllocation);
    assert_eq!(f.unbounded[0].ty, "String");
}

fn dummy_local() -> crate::floor_ir::Resolution {
    crate::floor_ir::Resolution::Local(ck_hir::LocalId(0))
}

// ---- MA1.2: the loop multiplier (plan.md §4's loop-sizing rule) ------------

#[test]
fn loop_factor_scales_an_alloc_site_by_the_declared_bound() {
    // A `List<Int, 4>` buffer allocated inside a `while<8>` body prices
    // × 8: (handle 8 + 4·8) × 8 = 320 — never a per-iteration slot reuse
    // assumption (escape analysis is post-MA4).
    let layout = FakeLayout::new();
    let mut b = BodyBuilder::new(span());
    let node = b.alloc(list_node(), span());
    b.record_type(node, list_ty(int(), 4));
    b.record_alloc_factor(node, 8);
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(node)));
    let body = b.finish();
    assert_eq!(
        frame_alloc_footprint(&body, &layout).bounded_bytes,
        (8 + 4 * 8) * 8
    );
}

#[test]
fn nested_loop_factors_multiply() {
    // A site under `while<3>` inside `while<4>` carries the recorded product
    // 12: (8 + 2·8) × 12 = 288. The pass records the product; the walk only
    // multiplies once.
    let layout = FakeLayout::new();
    let mut b = BodyBuilder::new(span());
    let node = b.alloc(list_node(), span());
    b.record_type(node, list_ty(int(), 2));
    b.record_alloc_factor(node, 12);
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(node)));
    let body = b.finish();
    assert_eq!(
        frame_alloc_footprint(&body, &layout).bounded_bytes,
        (8 + 2 * 8) * 12
    );
}

#[test]
fn a_factor_of_one_is_the_unrecorded_default() {
    // `record_alloc_factor(_, 1)` records nothing — a site outside any loop
    // prices exactly its type size, byte-identical to the pre-MA1.2 walk.
    let layout = FakeLayout::new();
    let mut b = BodyBuilder::new(span());
    let node = b.alloc(list_node(), span());
    b.record_type(node, list_ty(int(), 4));
    b.record_alloc_factor(node, 1);
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(node)));
    let body = b.finish();
    assert_eq!(
        frame_alloc_footprint(&body, &layout).bounded_bytes,
        8 + 4 * 8
    );
}

#[test]
fn an_unbounded_loop_site_stays_unbounded_not_scaled_away() {
    // An UNTYPED allocation in a loop is still one honest unbounded
    // component — ×N of unbounded is unbounded; the factor never fabricates
    // or erases a number.
    let layout = FakeLayout::new();
    let mut b = BodyBuilder::new(span());
    let node = b.alloc(list_node(), span());
    b.record_alloc_factor(node, 8);
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(Some(node)));
    let body = b.finish();
    let f = frame_alloc_footprint(&body, &layout);
    assert_eq!(f.bounded_bytes, 0);
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].reason, UnboundedReason::UntypedAllocation);
}
