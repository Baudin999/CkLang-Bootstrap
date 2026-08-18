//! Exhaustive unit tests for the FS5.0 arena-size calculation.
//!
//! The calculation is correctness-critical (the compiler must never emit a *bad*
//! arena size), so every composition rule, every scalar width, nesting, bounds,
//! the sum-vs-max distinction, the unbounded (honesty) cases, and the real
//! interner-backed adapter are pinned with **exact byte** assertions.

use std::collections::HashMap;

use ck_hir::{Symbol, TypeId};

use super::{
    ArenaSize, CallStack, Mailbox, TypeLayout, UnboundedReason, arena_size, frame_layout, type_size,
};
use ck_hir::LeafRepr;

use crate::{ConstValue, Ty};

mod assembly;
mod interner;

// ---- fixtures ------------------------------------------------------------

/// The `List` type id used across the fake-layout list tests.
const LIST: u32 = 100;
/// The well-known `String` / `EmptyString` ids the fake layout recognizes (the
/// fake twin of the interner's `string_id`/`empty_string_id`) — values V4.
const STRING: u32 = 110;
const EMPTY_STRING: u32 = 111;

/// A hand-rolled [`TypeLayout`] giving each test exact control over records,
/// variants, and the `List` id — no CST/interner state required.
#[derive(Default)]
pub(super) struct FakeLayout {
    list_id: Option<u32>,
    records: HashMap<u32, Vec<(String, Ty)>>,
    /// id → (declared arity, positional payload types).
    variants: HashMap<u32, (usize, Vec<Ty>)>,
    names: HashMap<u32, String>,
    /// id → leaf repr, mirroring the interner's leaf registry.
    leaves: HashMap<u32, LeafRepr>,
}

impl FakeLayout {
    pub(super) fn new() -> Self {
        // Every fake layout knows the scalar-leaf fixtures (the fake twin of
        // the interner's always-populated leaf registry).
        Self {
            list_id: Some(LIST),
            ..Self::default()
        }
        .leaf(INT, 64, true, false)
        .leaf(F64, 64, false, true)
        .leaf(I32, 32, true, false)
        .leaf(CHAR, 32, false, false)
        .leaf(U16, 16, false, false)
        .leaf(BOOL, 8, false, false)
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

    fn variant(mut self, id: u32, arity: usize, payload: &[Ty]) -> Self {
        self.variants.insert(id, (arity, payload.to_vec()));
        self.names.entry(id).or_insert_with(|| format!("V{id}"));
        self
    }

    fn named(mut self, id: u32, name: &str) -> Self {
        self.names.insert(id, name.to_owned());
        self
    }

    /// Register `id` as a scalar leaf with the given `{size, signed, float}`.
    fn leaf(mut self, id: u32, size: u64, signed: bool, float: bool) -> Self {
        self.leaves.insert(
            id,
            LeafRepr {
                size,
                signed,
                float,
            },
        );
        self
    }
}

impl TypeLayout for FakeLayout {
    fn is_list(&self, id: TypeId) -> bool {
        self.list_id == Some(id.0)
    }
    fn variant_arity(&self, id: TypeId) -> Option<usize> {
        self.variants.get(&id.0).map(|(a, _)| *a)
    }
    fn variant_payload(&self, id: TypeId, _args: &[Ty]) -> Vec<Ty> {
        self.variants
            .get(&id.0)
            .map(|(_, p)| p.clone())
            .unwrap_or_default()
    }
    fn record_fields(&self, id: TypeId) -> Vec<(String, Ty)> {
        self.records.get(&id.0).cloned().unwrap_or_default()
    }
    fn is_record(&self, id: TypeId) -> bool {
        // `.record(id, …)` inserts even a fieldless record into `records`, so an
        // empty registered record reports `true`; an id no test registered is an
        // opaque nominal and reports `false`.
        self.records.contains_key(&id.0)
    }
    fn type_name(&self, id: TypeId) -> String {
        self.names
            .get(&id.0)
            .cloned()
            .unwrap_or_else(|| format!("T{}", id.0))
    }
    fn leaf_width(&self, id: TypeId) -> Option<u64> {
        self.leaves.get(&id.0).map(|r| u64::from(r.byte_width()))
    }
    fn is_string(&self, id: TypeId) -> bool {
        id.0 == STRING
    }
    fn newtype_rep(&self, id: TypeId) -> Vec<(String, Ty)> {
        // The fake twin of `Types.ck`'s roster: `newtype String<size: Size>`,
        // `newtype EmptyString` and `newtype List<T, size: Size>` are declared
        // with the IDENTICAL `= (| position: usize, len: usize |)`
        // representation, so the fake gives all three the identical two-word
        // rep — the whole point being that no type carries a width constant on
        // either side of the trait.
        match id.0 {
            STRING | EMPTY_STRING | LIST => {
                vec![("position".to_owned(), int()), ("len".to_owned(), int())]
            }
            _ => Vec::new(),
        }
    }
}

// ---- Ty construction helpers --------------------------------------------

/// Fixed fabricated leaf ids the scalar tests register on their layouts.
const INT: u32 = 200; // {64, signed, int} — the default int word
const F64: u32 = 201;
const I32: u32 = 202;
const CHAR: u32 = 203;
const U16: u32 = 204;
const BOOL: u32 = 205;

fn int() -> Ty {
    nom(INT, vec![])
}
fn nom(id: u32, args: Vec<Ty>) -> Ty {
    Ty::Nominal {
        id: TypeId(id),
        args,
    }
}
fn rec(id: u32) -> Ty {
    nom(id, vec![])
}
/// A `String<8>` value — the well-known nominal the fake layout recognizes as
/// the two-word handle, carrying its written bound. The `size` arg is NOT
/// decoration: it is the content's maximum in bytes, so this type sizes to
/// `16 + 8`. `String_ty` avoids the `str_` prefix clash with std.
fn string_ty() -> Ty {
    nom(STRING, vec![size_arg(8)])
}
/// A `String` whose bound is NOT a written constant — the only String shape
/// that is still unbounded. Real source cannot spell it (bare `String` is
/// `String<64>` by the locked same-name alias), but a `size` parameter that is
/// still generic at the walk reaches the fold this way, and the unbounded path
/// has to keep its coverage.
fn unbounded_string_ty() -> Ty {
    nom(STRING, vec![])
}
/// The `EmptyString` nominal (no generic).
fn empty_string_ty() -> Ty {
    nom(EMPTY_STRING, vec![])
}
/// A `List<elem, n>` value argument.
fn size_arg(n: u64) -> Ty {
    Ty::Value {
        name: Symbol(0),
        ty: Box::new(int()),
        value: ConstValue::Int(n),
    }
}
fn list(elem: Ty, n: u64) -> Ty {
    nom(LIST, vec![elem, size_arg(n)])
}

/// The bounded byte total of `ty`, asserting it is fully bounded.
fn bounded(ty: &Ty, l: &FakeLayout) -> u64 {
    let s = type_size(ty, l);
    assert!(
        s.is_bounded(),
        "expected bounded, got unbounded {:?}",
        s.unbounded
    );
    s.bounded_bytes
}

// ---- scalars -------------------------------------------------------------

#[test]
fn scalar_widths_are_exact() {
    // The generic (float, size) width law, exercised repr-by-repr.
    let w = |size, signed, float| {
        LeafRepr {
            size,
            signed,
            float,
        }
        .byte_width()
    };
    assert_eq!(w(64, true, false), 8); // i64 / Int
    assert_eq!(w(64, false, true), 8); // f64
    assert_eq!(w(32, true, false), 4); // i32
    assert_eq!(w(32, false, false), 4); // Char
    assert_eq!(w(16, false, false), 2); // u16
    assert_eq!(w(8, false, false), 1); // Bool / u8 / byte
    assert_eq!(w(1, false, false), 1); // bit
    assert_eq!(w(8, false, true), 4); // f8 rides the f32 repr
}

#[test]
fn int_is_one_word() {
    assert_eq!(bounded(&int(), &FakeLayout::new()), 8);
}
#[test]
fn f64_is_one_word() {
    assert_eq!(bounded(&nom(F64, vec![]), &FakeLayout::new()), 8);
}
#[test]
fn i32_is_four_bytes() {
    assert_eq!(bounded(&nom(I32, vec![]), &FakeLayout::new()), 4);
}
#[test]
fn char_is_four_bytes() {
    assert_eq!(bounded(&nom(CHAR, vec![]), &FakeLayout::new()), 4);
}
#[test]
fn u16_is_two_bytes() {
    assert_eq!(bounded(&nom(U16, vec![]), &FakeLayout::new()), 2);
}
#[test]
fn bool_is_one_byte() {
    assert_eq!(bounded(&nom(BOOL, vec![]), &FakeLayout::new()), 1);
}

#[test]
fn unit_is_zero() {
    assert_eq!(bounded(&Ty::Unit, &FakeLayout::new()), 0);
}
#[test]
fn nothing_is_zero() {
    assert_eq!(bounded(&Ty::Nothing, &FakeLayout::new()), 0);
}

#[test]
fn string_is_its_fixed_handle_plus_its_written_bound() {
    // `newtype String<size: Size>` composes `Sized<String, size>`, so `size` IS
    // the content's maximum in bytes: handle (16) + content (8).
    let s = type_size(&string_ty(), &FakeLayout::new());
    assert_eq!(s.bounded_bytes, 16 + 8, "the (ptr, len) handle + 8 content");
    assert!(
        s.unbounded.is_empty(),
        "a written bound leaves nothing unproven: {:?}",
        s.unbounded
    );
    assert!(s.is_bounded());
}

#[test]
fn a_string_bound_that_is_not_written_stays_unbounded() {
    // The residue, and the reason the reason-code survives: no written
    // constant, so no number is invented for the content.
    let s = type_size(&unbounded_string_ty(), &FakeLayout::new());
    assert_eq!(s.bounded_bytes, 16, "the handle is still fixed");
    assert_eq!(s.unbounded.len(), 1);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::StringContent);
    assert_eq!(s.unbounded[0].ty, "String");
    assert!(!s.is_bounded());
}

#[test]
fn empty_string_is_fully_bounded() {
    // `""` is statically empty: fixed handle, known-empty content, no unbounded.
    let s = type_size(&empty_string_ty(), &FakeLayout::new());
    assert_eq!(s.bounded_bytes, 16);
    assert!(s.is_bounded());
}

#[test]
fn generic_param_is_unbounded() {
    let s = type_size(&Ty::Var(crate::TypeVarId(0)), &FakeLayout::new());
    assert_eq!(s.bounded_bytes, 0);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::GenericParam);
}
#[test]
fn unknown_is_unbounded() {
    let s = type_size(&Ty::Unknown, &FakeLayout::new());
    assert_eq!(s.unbounded[0].reason, UnboundedReason::UnknownType);
}
#[test]
fn fn_type_is_unbounded() {
    let f = Ty::func(vec![int()], int());
    let s = type_size(&f, &FakeLayout::new());
    assert_eq!(s.unbounded[0].reason, UnboundedReason::Opaque);
}
#[test]
fn error_existential_is_unbounded() {
    let e = Ty::Existential(crate::ExistentialKind::Error);
    let s = type_size(&e, &FakeLayout::new());
    assert_eq!(s.unbounded[0].reason, UnboundedReason::Opaque);
}

// ---- records: Σ of fields ------------------------------------------------

#[test]
fn empty_record_is_zero() {
    // A *declared* record with no fields legitimately sizes to 0 bytes — and is
    // NOT confused with the opaque nominal below (it is registered as a record).
    let l = FakeLayout::new().record(1, &[]);
    assert_eq!(bounded(&rec(1), &l), 0);
}

#[test]
fn opaque_nominal_is_unbounded_not_a_fabricated_zero() {
    // Adversarial-review Finding 1: a nominal that is neither a list, a variant,
    // nor a *declared record* (id 42 was registered nowhere — it models a
    // `newtype` / `type` alias / bare resolved type). It must be reported
    // UNBOUNDED (Opaque), never sized to a silent, fabricated 0.
    let l = FakeLayout::new().named(42, "Region");
    let s = type_size(&rec(42), &l);
    assert!(
        !s.is_bounded(),
        "an opaque nominal must not be reported bounded"
    );
    assert_eq!(
        s.bounded_bytes, 0,
        "no fabricated bytes for an opaque nominal"
    );
    assert_eq!(s.unbounded.len(), 1);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::Opaque);
    assert_eq!(s.unbounded[0].ty, "Region");
}

#[test]
fn empty_record_and_opaque_nominal_are_distinguished() {
    // The two cases share an empty field list but must size differently: the
    // registered empty record is bounded-0; the unregistered nominal is Opaque.
    let l = FakeLayout::new().record(1, &[]).named(2, "Handle");
    let reg = type_size(&rec(1), &l);
    let opq = type_size(&rec(2), &l);
    assert!(reg.is_bounded() && reg.bounded_bytes == 0);
    assert!(!opq.is_bounded());
    assert_eq!(opq.unbounded[0].reason, UnboundedReason::Opaque);
}
#[test]
fn single_int_field_is_one_word() {
    let l = FakeLayout::new().record(1, &[("x", int())]);
    assert_eq!(bounded(&rec(1), &l), 8);
}
#[test]
fn two_int_fields_sum() {
    let l = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    assert_eq!(bounded(&rec(1), &l), 16);
}
#[test]
fn mixed_width_fields_sum() {
    let l = FakeLayout::new().record(1, &[("n", int()), ("b", nom(BOOL, vec![]))]);
    assert_eq!(bounded(&rec(1), &l), 9);
}
#[test]
fn three_sub_word_fields_sum() {
    let l = FakeLayout::new().record(
        1,
        &[
            ("a", nom(I32, vec![])),
            ("b", nom(U16, vec![])),
            ("c", nom(BOOL, vec![])),
        ],
    );
    assert_eq!(bounded(&rec(1), &l), 7);
}
#[test]
fn field_order_does_not_change_total() {
    let a = FakeLayout::new().record(1, &[("x", int()), ("s", string_ty())]);
    let b = FakeLayout::new().record(1, &[("s", string_ty()), ("x", int())]);
    assert_eq!(
        type_size(&rec(1), &a).bounded_bytes,
        type_size(&rec(1), &b).bounded_bytes,
    );
    assert_eq!(type_size(&rec(1), &a).bounded_bytes, 8 + 16 + 8);
}
#[test]
fn record_with_string_field_is_bounded_by_the_field_s_written_bound() {
    let l = FakeLayout::new().record(1, &[("id", int()), ("name", string_ty())]);
    let s = type_size(&rec(1), &l);
    assert_eq!(
        s.bounded_bytes,
        8 + 16 + 8,
        "8 (Int) + 16 (String handle) + 8 (its written content bound)"
    );
    assert!(s.is_bounded(), "a String-bearing record now has a number");
}
#[test]
fn record_of_all_scalars() {
    let l = FakeLayout::new().record(
        1,
        &[
            ("i", int()),
            ("f", nom(F64, vec![])),
            ("c", nom(CHAR, vec![])),
            ("b", nom(BOOL, vec![])),
        ],
    );
    assert_eq!(bounded(&rec(1), &l), 8 + 8 + 4 + 1);
}

// ---- variants / data: max of cases + tag ---------------------------------

#[test]
fn bare_union_two_cases_is_a_single_tag() {
    // Two payload-free variants: max(0, 0) + tag = 8.
    let l = FakeLayout::new().variant(1, 0, &[]).variant(2, 0, &[]);
    let u = Ty::union([rec(1), rec(2)]);
    assert_eq!(bounded(&u, &l), 8);
}
#[test]
fn bare_union_three_cases_is_still_one_tag() {
    let l = FakeLayout::new()
        .variant(1, 0, &[])
        .variant(2, 0, &[])
        .variant(3, 0, &[]);
    let u = Ty::union([rec(1), rec(2), rec(3)]);
    assert_eq!(bounded(&u, &l), 8);
}
#[test]
fn payload_variants_take_max_plus_tag() {
    // Circle(Int), Square(Int): max(8, 8) + tag = 16.
    let l = FakeLayout::new()
        .variant(1, 1, &[int()])
        .variant(2, 1, &[int()]);
    let u = Ty::union([rec(1), rec(2)]);
    assert_eq!(bounded(&u, &l), 16);
}
#[test]
fn variant_size_is_max_not_sum() {
    // THE distinguisher: case A payload [Int] (8), case B payload [Int, Int]
    // (16). Sum would be 8 + 16 + tag = 32; the correct MAX is 16 + tag = 24.
    let l = FakeLayout::new()
        .variant(1, 1, &[int()])
        .variant(2, 2, &[int(), int()]);
    let u = Ty::union([rec(1), rec(2)]);
    assert_eq!(bounded(&u, &l), 24, "max(8, 16) + tag, never the sum 32");
}
#[test]
fn union_of_plain_records_takes_max_plus_tag() {
    // Cat{Int,Int}=16, Dog{Int}=8 → max 16 + tag = 24 (records, not variants).
    let l = FakeLayout::new()
        .record(1, &[("a", int()), ("b", int())])
        .record(2, &[("a", int())]);
    let u = Ty::union([rec(1), rec(2)]);
    assert_eq!(bounded(&u, &l), 24);
}
#[test]
fn union_with_larger_first_case_still_maxes() {
    // Ensure it is not "first case wins": big case first, small second.
    let l = FakeLayout::new()
        .variant(1, 2, &[int(), int()])
        .variant(2, 1, &[int()]);
    let u = Ty::union([rec(1), rec(2)]);
    assert_eq!(bounded(&u, &l), 24);
}
#[test]
fn standalone_bare_variant_is_a_tag() {
    let l = FakeLayout::new().variant(1, 0, &[]);
    assert_eq!(bounded(&rec(1), &l), 8);
}
#[test]
fn standalone_payload_variant_is_tag_plus_payload() {
    // A standalone `Some(Int)` value = tag + payload = 8 + 8.
    let l = FakeLayout::new().variant(1, 1, &[int()]);
    assert_eq!(bounded(&rec(1), &l), 16);
}
#[test]
fn variant_with_string_payload_is_bounded_by_the_payload_s_bound() {
    let l = FakeLayout::new()
        .variant(1, 1, &[string_ty()])
        .variant(2, 0, &[]);
    let u = Ty::union([rec(1), rec(2)]);
    let s = type_size(&u, &l);
    assert_eq!(
        s.bounded_bytes,
        8 + 24,
        "tag + max(16 String handle + 8 content, 0)"
    );
    assert!(s.is_bounded());
}
#[test]
fn named_payload_variant_is_reported_unbounded() {
    // arity 2 but no positional payload collected → not representable.
    let l = FakeLayout::new().variant(1, 2, &[]).named(1, "Auth");
    let s = type_size(&rec(1), &l);
    assert_eq!(s.unbounded.len(), 1);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::NamedPayloadVariant);
    assert_eq!(s.unbounded[0].ty, "Auth");
}
#[test]
fn payload_free_variant_in_union_with_payload_case() {
    // None (arity 0) alongside Some(Int): tag + max(0, 8) = 16.
    let l = FakeLayout::new().variant(1, 1, &[int()]).variant(2, 0, &[]);
    let u = Ty::union([rec(1), rec(2)]);
    assert_eq!(bounded(&u, &l), 16);
}

// ---- bounded lists: descriptor + N × stride ------------------------------
// The descriptor is the `(position, len)` pair `Types.ck` declares for BOTH
// `List<T, size>` and `String<size>` — 16 bytes, read off the declaration by
// `TypeLayout::newtype_rep`, never a constant. It was 8 while a stale
// `LIST_HANDLE_BYTES` outlived the deleted `ValueRepr::ListPtr`.

#[test]
fn list_of_int_n4() {
    let l = FakeLayout::new();
    assert_eq!(bounded(&list(int(), 4), &l), 16 + 4 * 8);
}
#[test]
fn list_of_int_n0_is_descriptor_only() {
    // An empty bound is the descriptor alone — and the descriptor is the same
    // two words a `String` carries, so this is the cell that would have caught
    // the drift on its own.
    let l = FakeLayout::new();
    assert_eq!(bounded(&list(int(), 0), &l), 16);
    assert_eq!(
        bounded(&list(int(), 0), &l),
        type_size(&nom(STRING, vec![size_arg(0)]), &l).bounded_bytes,
        "`List` and `String` declare the IDENTICAL representation in Types.ck \
         — compared at the same bound, both are the descriptor alone"
    );
}
#[test]
fn list_of_int_n1() {
    let l = FakeLayout::new();
    assert_eq!(bounded(&list(int(), 1), &l), 16 + 8);
}
#[test]
fn list_of_int_n12() {
    let l = FakeLayout::new();
    assert_eq!(bounded(&list(int(), 12), &l), 16 + 12 * 8);
}
#[test]
fn list_of_records_uses_record_stride() {
    // stride = record{Int, Int} = 16; List<_, 3> = 16 + 3 * 16.
    let l = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    assert_eq!(bounded(&list(rec(1), 3), &l), 16 + 3 * 16);
}
#[test]
fn list_of_strings_composes_both_written_bounds() {
    // Bounds compose (CLAUDE.md §1.4): the list's N multiplies the element's
    // FULL footprint, and a String's full footprint now includes its content.
    let l = FakeLayout::new();
    let s = type_size(&list(string_ty(), 4), &l);
    assert_eq!(
        s.bounded_bytes,
        16 + 4 * (16 + 8),
        "the list's own descriptor + 4 × (String descriptor + its 8 content)"
    );
    assert!(s.is_bounded());
}
#[test]
fn list_without_bound_is_unbounded() {
    // `List<Int>` (no N): descriptor counted, content unbounded.
    let l = FakeLayout::new().named(LIST, "List");
    let ty = nom(LIST, vec![int()]);
    let s = type_size(&ty, &l);
    assert_eq!(s.bounded_bytes, 16);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::ListWithoutBound);
    assert_eq!(s.unbounded[0].ty, "List");
}
#[test]
fn list_without_element_is_unbounded() {
    let l = FakeLayout::new();
    let ty = nom(LIST, vec![]);
    let s = type_size(&ty, &l);
    assert_eq!(s.bounded_bytes, 0);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::ListWithoutBound);
}

// ---- nesting -------------------------------------------------------------

#[test]
fn record_of_records() {
    // outer { inner: {Int, Int}, tail: Int } = 16 + 8.
    let l = FakeLayout::new()
        .record(1, &[("a", int()), ("b", int())])
        .record(2, &[("inner", rec(1)), ("tail", int())]);
    assert_eq!(bounded(&rec(2), &l), 24);
}
#[test]
fn record_with_list_field() {
    // { items: List<Int, 3>, n: Int } = (16 + 24) + 8.
    let l = FakeLayout::new().record(1, &[("items", list(int(), 3)), ("n", int())]);
    assert_eq!(bounded(&rec(1), &l), 16 + 24 + 8);
}
#[test]
fn list_of_records_with_string_field() {
    // List<{id:Int, name:String<8>}, 2> = 16 + 2 × (8 + 16 + 8): three written
    // bounds composing through record, String and list in one walk.
    let l = FakeLayout::new().record(1, &[("id", int()), ("name", string_ty())]);
    let s = type_size(&list(rec(1), 2), &l);
    assert_eq!(s.bounded_bytes, 16 + 2 * 32);
    assert!(s.is_bounded());
}
#[test]
fn variant_with_record_payload() {
    // Union[Wrap({Int, Int})] alongside a bare case: tag + max(16, 0) = 24.
    let l = FakeLayout::new()
        .record(9, &[("a", int()), ("b", int())])
        .variant(1, 1, &[rec(9)])
        .variant(2, 0, &[]);
    let u = Ty::union([rec(1), rec(2)]);
    assert_eq!(bounded(&u, &l), 24);
}
#[test]
fn deeply_nested_three_levels() {
    // level3{Int} → level2{level3} → level1{level2} = 8.
    let l = FakeLayout::new()
        .record(3, &[("v", int())])
        .record(2, &[("l3", rec(3))])
        .record(1, &[("l2", rec(2))]);
    assert_eq!(bounded(&rec(1), &l), 8);
}
#[test]
fn nested_unbounded_reports_full_path() {
    // outer.inner.name : String — path composes through the nesting.
    let l = FakeLayout::new()
        .record(2, &[("name", unbounded_string_ty())])
        .record(1, &[("inner", rec(2))]);
    let s = type_size(&rec(1), &l);
    assert_eq!(s.unbounded.len(), 1);
    assert_eq!(s.unbounded[0].path, "inner.name");
}
#[test]
fn list_element_unbounded_reports_element_path() {
    let l = FakeLayout::new().named(LIST, "List");
    let s = type_size(&list(unbounded_string_ty(), 2), &l);
    assert_eq!(s.unbounded[0].path, "[]");
}
#[test]
fn deep_record_list_record_mix() {
    // { rows: List<{k:Int, v:Int}, 4>, flag: Bool } = (16 + 4*16) + 1.
    let l = FakeLayout::new()
        .record(9, &[("k", int()), ("v", int())])
        .record(1, &[("rows", list(rec(9), 4)), ("flag", nom(BOOL, vec![]))]);
    assert_eq!(bounded(&rec(1), &l), 16 + 4 * 16 + 1);
}

// ---- recursion (cycle) detection -----------------------------------------

#[test]
fn self_referential_record_is_unbounded() {
    let l = FakeLayout::new()
        .record(1, &[("me", rec(1))])
        .named(1, "Node");
    let s = type_size(&rec(1), &l);
    assert_eq!(s.unbounded.len(), 1);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::Recursive);
}
#[test]
fn mutually_recursive_records_are_unbounded() {
    let l = FakeLayout::new()
        .record(1, &[("b", rec(2))])
        .record(2, &[("a", rec(1))]);
    let s = type_size(&rec(1), &l);
    assert!(!s.is_bounded());
    assert!(
        s.unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::Recursive)
    );
}
#[test]
fn self_referential_variant_is_unbounded() {
    // A variant whose payload is its own type.
    let l = FakeLayout::new().variant(1, 1, &[rec(1)]).named(1, "Cons");
    let s = type_size(&rec(1), &l);
    assert!(
        s.unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::Recursive)
    );
}

// ---- function frames -----------------------------------------------------

#[test]
fn empty_frame_is_zero() {
    assert_eq!(frame_layout(&[], &FakeLayout::new()).size.bounded_bytes, 0);
}
#[test]
fn frame_of_one_int() {
    assert_eq!(
        frame_layout(&[int()], &FakeLayout::new())
            .size
            .bounded_bytes,
        8
    );
}
#[test]
fn frame_sums_its_locals() {
    let l = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let f = frame_layout(&[int(), rec(1), int()], &l).size;
    assert_eq!(f.bounded_bytes, 8 + 16 + 8);
    assert!(f.is_bounded());
}
#[test]
fn frame_with_string_local_is_bounded() {
    let f = frame_layout(&[int(), string_ty()], &FakeLayout::new()).size;
    assert_eq!(f.bounded_bytes, 8 + 16 + 8);
    assert!(f.is_bounded(), "a String local no longer poisons the frame");
}
#[test]
fn frame_with_an_unbounded_string_local_reports_its_slot() {
    let f = frame_layout(&[int(), unbounded_string_ty()], &FakeLayout::new()).size;
    assert_eq!(f.bounded_bytes, 24);
    assert_eq!(f.unbounded.len(), 1);
    assert_eq!(f.unbounded[0].path, "1", "the second local");
}
#[test]
fn frame_with_list_local() {
    let f = frame_layout(&[list(int(), 5)], &FakeLayout::new()).size;
    assert_eq!(f.bounded_bytes, 16 + 5 * 8);
}

// ---- the frame PLEX: slots at offsets, by the one running Σ ---------------

#[test]
fn frame_slots_sit_at_the_running_sum() {
    let l = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let plex = frame_layout(&[int(), rec(1), int()], &l);
    let offsets: Vec<Option<u64>> = plex.slots.iter().map(|s| s.offset).collect();
    assert_eq!(offsets, vec![Some(0), Some(8), Some(24)]);
    assert_eq!(plex.size.bounded_bytes, 32);
}

/// The plex total IS the Σ of its slots' sizes — the invariant that made a
/// separate `frame_size` entry point unnecessary, and that must keep holding
/// now that the total is the only way to ask.
#[test]
fn a_frame_total_is_the_sum_of_its_slot_sizes() {
    let l = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let plex = frame_layout(&[int(), rec(1), string_ty()], &l);
    let summed: u64 = plex.slots.iter().map(|s| s.size.bounded_bytes).sum();
    assert_eq!(plex.size.bounded_bytes, summed);
}

#[test]
fn an_offset_behind_an_unbounded_slot_is_not_claimed() {
    let plex = frame_layout(&[int(), unbounded_string_ty(), int()], &FakeLayout::new());
    let offsets: Vec<Option<u64>> = plex.slots.iter().map(|s| s.offset).collect();
    assert_eq!(
        offsets,
        vec![Some(0), Some(8), None],
        "a slot placed after an unprovable width has no provable offset"
    );
}

// ---- per-actor assembly + named factors ----------------------------------

#[test]
fn arena_size_state_region_sums_fields() {
    let a = arena_size(&[int(), int()], &[], &FakeLayout::new());
    assert_eq!(a.state_bytes, 16);
    assert_eq!(a.call_stack.frame_bytes, 0);
    assert_eq!(a.bounded_bytes(), 16);
    assert!(a.is_bounded());
}
#[test]
fn arena_size_adds_call_chain_frames() {
    let chain = vec![vec![int(), int()], vec![int()]];
    let a = arena_size(&[int()], &chain, &FakeLayout::new());
    assert_eq!(a.state_bytes, 8);
    assert_eq!(a.call_stack.frame_bytes, 16 + 8);
    assert_eq!(a.bounded_bytes(), 8 + 24);
}
#[test]
fn arena_size_recursion_depth_defaults_to_one() {
    let a = arena_size(&[int()], &[vec![int()]], &FakeLayout::new());
    assert_eq!(a.call_stack.recursion_depth, 1);
}
#[test]
fn arena_size_mailbox_defaults_to_zero() {
    let a = arena_size(&[int()], &[], &FakeLayout::new());
    assert!(a.mailbox.terms.is_empty());
    assert_eq!(a.mailbox.bytes(), 0);
}
#[test]
fn call_stack_bytes_multiplies_by_depth() {
    let cs = CallStack {
        frame_bytes: 24,
        recursion_depth: 3,
    };
    assert_eq!(cs.bytes(), 72);
}
#[test]
fn mailbox_bytes_sums_each_receives_header_plus_its_own_slots() {
    // Two receive fns of different depth and width: each pays Slots.ck's
    // 16-byte header plus its OWN `concurrency × (stamp + message)`.
    let mb = Mailbox::from_terms([("A".to_owned(), 8, 8), ("B".to_owned(), 2, 0)]);
    assert_eq!(mb.bytes(), (16 + 8 * 16) + (16 + 2 * 8));
}
#[test]
fn arena_bounded_bytes_sums_all_three_regions() {
    let a = ArenaSize {
        state_bytes: 10,
        call_stack: CallStack {
            frame_bytes: 20,
            recursion_depth: 2,
        },
        mailbox: Mailbox::from_terms([("M".to_owned(), 3, 0)]),
        unbounded: Vec::new(),
    };
    // state 10 + call_stack (20 × 2 = 40) + mailbox (header 16 + 3 × 8 = 40).
    assert_eq!(a.bounded_bytes(), 10 + 40 + 40);
    assert!(a.is_bounded());
}
#[test]
fn arena_size_is_bounded_with_a_string_state_field() {
    let a = arena_size(&[string_ty()], &[], &FakeLayout::new());
    assert!(a.is_bounded(), "a String state field now sizes");
    assert_eq!(a.state_bytes, 16 + 8);
}
#[test]
fn arena_size_is_unbounded_with_an_unbounded_string_state_field() {
    let a = arena_size(&[unbounded_string_ty()], &[], &FakeLayout::new());
    assert!(!a.is_bounded());
    assert_eq!(a.state_bytes, 16);
    assert_eq!(a.unbounded[0].path, "state.0");
}
#[test]
fn arena_size_prefixes_state_and_stack_unbounded() {
    let a = arena_size(
        &[unbounded_string_ty()],
        &[vec![unbounded_string_ty()]],
        &FakeLayout::new(),
    );
    assert_eq!(a.unbounded.len(), 2);
    assert!(a.unbounded.iter().any(|c| c.path == "state.0"));
    assert!(a.unbounded.iter().any(|c| c.path == "stack.0.0"));
}
