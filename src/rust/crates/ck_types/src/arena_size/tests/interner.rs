//! Tests for [`InternerLayout`] — the real interner + type-table adapter.

use ck_hir::{DataInfo, FieldData, Interner, TypeData, TypeId, VariantInfo};
use ck_span::{BytePos, FileId, Span};

use ck_hir::LeafRepr;

use super::{nom, size_arg};
use crate::arena_size::{InternerLayout, TypeLayout, UnboundedReason, arena_size, type_size};
use crate::{FieldTypeTable, PayloadTypeTable, Ty};

fn span() -> Span {
    Span::new(FileId(0), BytePos(0), BytePos(0))
}

/// Register an `i64`-shaped leaf named `Int` in the interner and return its
/// nominal — the interner twin of the parent module's `int()` fixture.
fn int_in(interner: &mut Interner) -> Ty {
    let sym = interner.intern("i64");
    if let Some(id) = interner.well_known_scalar(sym) {
        return Ty::nominal(id, vec![]);
    }
    let id = alloc_type(interner, "i64");
    interner.register_leaf(
        id,
        sym,
        LeafRepr {
            size: 64,
            signed: true,
            float: false,
        },
    );
    Ty::nominal(id, vec![])
}

/// Register a `String` type in the interner (binding `string_id`, with the
/// declared representation `Types.ck` gives it) and return its nominal — the
/// interner twin of the parent module's `string_ty()` fixture (values V4:
/// `String` sizes as its declared descriptor + unbounded content, recognized
/// by `string_id`, never by name).
fn string_in(interner: &mut Interner, fields: &mut FieldTypeTable) -> Ty {
    let id = alloc_type(interner, "String");
    interner.register_string_id(id);
    register_descriptor_rep(interner, fields, id);
    Ty::nominal(id, vec![size_arg(8)])
}

/// Register `Types.ck`'s `= (| position: usize, len: usize |)` representation
/// on `id` — the ONE declaration both `newtype String<size: Size>` and
/// `newtype List<T, size: Size>` carry, and the only place either type's width
/// comes from (there is no byte constant for it in `arena_size`). A fixture
/// that binds `string_id` / the list id WITHOUT this is a type whose
/// declaration says nothing, and sizes as honestly opaque.
fn register_descriptor_rep(interner: &mut Interner, fields: &mut FieldTypeTable, id: TypeId) {
    let usize_ty = int_in(interner);
    let position = add_field(interner, fields, "position", usize_ty.clone());
    let len = add_field(interner, fields, "len", usize_ty);
    interner.register_newtype_rep(id, vec![position, len]);
}

fn alloc_type(interner: &mut Interner, name: &str) -> TypeId {
    let sym = interner.intern(name);
    interner.alloc_type(TypeData {
        name: sym,
        span: span(),
    })
}

fn add_field(
    interner: &mut Interner,
    fields: &mut FieldTypeTable,
    name: &str,
    ty: Ty,
) -> ck_hir::FieldId {
    let sym = interner.intern(name);
    let id = interner.alloc_field(FieldData {
        name: sym,
        span: span(),
        has_default: false,
    });
    fields.insert_for_test(id, ty);
    id
}

#[test]
fn interner_layout_sizes_a_record() {
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let rid = alloc_type(&mut interner, "Point");
    let int = int_in(&mut interner);
    let f1 = add_field(&mut interner, &mut fields, "x", int.clone());
    let f2 = add_field(&mut interner, &mut fields, "y", int);
    interner.register_record_fields(rid, vec![f1, f2]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    assert_eq!(type_size(&nom(rid.0, vec![]), &layout).bounded_bytes, 16);
}
#[test]
fn interner_layout_string_field_is_bounded_by_its_written_bound() {
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let rid = alloc_type(&mut interner, "User");
    let int = int_in(&mut interner);
    let f1 = add_field(&mut interner, &mut fields, "id", int);
    let string = string_in(&mut interner, &mut fields);
    let f2 = add_field(&mut interner, &mut fields, "name", string);
    interner.register_record_fields(rid, vec![f1, f2]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    let s = type_size(&nom(rid.0, vec![]), &layout);
    assert_eq!(
        s.bounded_bytes,
        8 + 16 + 8,
        "Int + String handle + the String's written 8-byte content bound"
    );
    assert!(
        s.unbounded.is_empty(),
        "the real interner layout reads the bound too: {:?}",
        s.unbounded
    );
}
#[test]
fn interner_layout_missing_field_type_reads_unknown() {
    let mut interner = Interner::new();
    let fields = FieldTypeTable::new(); // deliberately empty
    let payloads = PayloadTypeTable::new();
    let rid = alloc_type(&mut interner, "Bad");
    let sym = interner.intern("f");
    let fid = interner.alloc_field(FieldData {
        name: sym,
        span: span(),
        has_default: false,
    });
    interner.register_record_fields(rid, vec![fid]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    let s = type_size(&nom(rid.0, vec![]), &layout);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::UnknownType);
}
#[test]
fn interner_layout_detects_the_list_type() {
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let list_id = alloc_type(&mut interner, "List");
    register_descriptor_rep(&mut interner, &mut fields, list_id);
    let int = int_in(&mut interner);

    let layout = InternerLayout::new(&interner, &fields, &payloads, Some(list_id));
    assert!(layout.is_list(list_id));
    let ty = nom(list_id.0, vec![int, size_arg(3)]);
    // The DECLARED descriptor (16) + 3 element words — not a buffer-pointer
    // word. `List` and `String` declare the identical representation.
    assert_eq!(type_size(&ty, &layout).bounded_bytes, 16 + 3 * 8);
}

#[test]
fn interner_layout_list_without_a_declared_rep_is_opaque() {
    // The honesty guard behind the declaration-read law: a list type whose
    // declaration registered NO representation has no calculable descriptor,
    // so it is reported unbounded rather than given a fabricated width. This
    // is the arm a hand-written `LIST_HANDLE_BYTES` constant used to hide.
    let mut interner = Interner::new();
    let fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let list_id = alloc_type(&mut interner, "List");
    let int = int_in(&mut interner);

    let layout = InternerLayout::new(&interner, &fields, &payloads, Some(list_id));
    let ty = nom(list_id.0, vec![int, size_arg(3)]);
    let s = type_size(&ty, &layout);
    assert_eq!(s.bounded_bytes, 0);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::Opaque);
}

#[test]
fn interner_layout_string_and_list_descriptors_are_identical() {
    // `Types.ck` declares `newtype String<size: Size>` and
    // `newtype List<T, size: Size>` with the IDENTICAL
    // `= (| position: usize, len: usize |)` representation. Both widths are
    // read off that one table, so they cannot drift apart — which is exactly
    // what happened while each had its own constant.
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let string = string_in(&mut interner, &mut fields);
    let list_id = alloc_type(&mut interner, "List");
    register_descriptor_rep(&mut interner, &mut fields, list_id);
    // A zero-bounded list is its descriptor alone.
    let list_ty = nom(list_id.0, vec![int_in(&mut interner), size_arg(0)]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, Some(list_id));
    // Compare the two at the SAME bound (zero), so what is being asserted is
    // the shared descriptor and not the content term either one adds on top.
    let Ty::Nominal { id: string_id, .. } = string else {
        panic!("`string_in` builds a nominal");
    };
    let string_bytes = type_size(&nom(string_id.0, vec![size_arg(0)]), &layout).bounded_bytes;
    let list_bytes = type_size(&list_ty, &layout).bounded_bytes;
    assert_eq!(string_bytes, 16);
    assert_eq!(list_bytes, string_bytes);
}
#[test]
fn interner_layout_sizes_a_payload_variant() {
    let mut interner = Interner::new();
    let fields = FieldTypeTable::new();
    let mut payloads = PayloadTypeTable::new();
    let parent = alloc_type(&mut interner, "Maybe");
    let some_id = alloc_type(&mut interner, "Some");
    let none_id = alloc_type(&mut interner, "None");
    let some_name = interner.intern("Some");
    let none_name = interner.intern("None");
    interner.register_data(
        parent,
        DataInfo {
            variants: vec![
                VariantInfo {
                    name: some_name,
                    type_id: some_id,
                    payload_arity: 1,
                },
                VariantInfo {
                    name: none_name,
                    type_id: none_id,
                    payload_arity: 0,
                },
            ],
        },
    );
    payloads.insert_for_test(some_id, vec![int_in(&mut interner)]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    // The lowered union `Some(Int) or None`: tag + max(8, 0) = 16.
    let u = Ty::union([nom(some_id.0, vec![]), nom(none_id.0, vec![])]);
    assert_eq!(type_size(&u, &layout).bounded_bytes, 16);
    // A standalone `Some(Int)` value = tag + payload = 16.
    assert_eq!(
        type_size(&nom(some_id.0, vec![]), &layout).bounded_bytes,
        16
    );
    // A standalone `None` = tag only = 8.
    assert_eq!(type_size(&nom(none_id.0, vec![]), &layout).bounded_bytes, 8);
}
#[test]
fn interner_layout_named_payload_variant_is_unbounded() {
    let mut interner = Interner::new();
    let fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new(); // no positional payload collected
    let parent = alloc_type(&mut interner, "Event");
    let auth_id = alloc_type(&mut interner, "Auth");
    let auth_name = interner.intern("Auth");
    interner.register_data(
        parent,
        DataInfo {
            variants: vec![VariantInfo {
                name: auth_name,
                type_id: auth_id,
                payload_arity: 2,
            }],
        },
    );

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    let s = type_size(&nom(auth_id.0, vec![]), &layout);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::NamedPayloadVariant);
}
#[test]
fn interner_layout_detects_recursion() {
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let rid = alloc_type(&mut interner, "Node");
    let f1 = add_field(&mut interner, &mut fields, "next", nom(0, vec![]));
    // Point the field type at the record's own id.
    fields.insert_for_test(
        f1,
        Ty::Nominal {
            id: rid,
            args: vec![],
        },
    );
    interner.register_record_fields(rid, vec![f1]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    let s = type_size(
        &Ty::Nominal {
            id: rid,
            args: vec![],
        },
        &layout,
    );
    assert!(
        s.unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::Recursive)
    );
}
#[test]
fn interner_layout_newtype_sizes_by_its_declared_rep_without_a_well_known_id() {
    // The ONE declaration-read law, on a `newtype` the compiler knows NOTHING
    // about: no `string_id`, no `empty_string_id`, no list id, no leaf repr —
    // just `newtype Geo = (| lat: f64, lon: f64 |)`'s two registered components.
    // It sizes to their Σ. Before this law only the well-known ids reached
    // `descriptor_size`, so `Geo` reported Opaque here while `record_abi` gave
    // the same declaration a 16-byte flat layout — two answers, one declaration.
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let geo = alloc_type(&mut interner, "Geo");
    let float = int_in(&mut interner); // an 8-byte leaf; the slot count is the law
    let lat = add_field(&mut interner, &mut fields, "lat", float.clone());
    let lon = add_field(&mut interner, &mut fields, "lon", float);
    interner.register_newtype_rep(geo, vec![lat, lon]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    assert!(!layout.is_record(geo), "a newtype is not a record");
    assert!(
        !layout.is_string(geo),
        "and it is not the well-known String"
    );
    let s = type_size(&nom(geo.0, vec![]), &layout);
    assert!(s.is_bounded(), "its declaration bounds it");
    assert_eq!(s.bounded_bytes, 16);
}

#[test]
fn interner_layout_empty_string_sizes_16_without_reading_strings_declaration() {
    // `EmptyString` is `newtype EmptyString = (| position, len |)` — it spells
    // its own descriptor, so it sizes to 16 through the same law `Geo` does,
    // with `empty_string_id` NEVER bound here. That is the whole retirement of
    // the old carve-out, which reached across to `String`'s declaration because
    // `record EmptyString {}` spelled no representation and would otherwise
    // have sized 0 — disagreeing with the two words a `""` actually crosses as.
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let empty = alloc_type(&mut interner, "EmptyString");
    register_descriptor_rep(&mut interner, &mut fields, empty);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    assert_eq!(interner.string_id(), None, "no String declaration to read");
    assert_eq!(
        interner.empty_string_id(),
        None,
        "and no id-keyed recognition"
    );
    let s = type_size(&nom(empty.0, vec![]), &layout);
    assert!(s.is_bounded(), "statically empty: no content component");
    assert_eq!(s.bounded_bytes, 16);
}

#[test]
fn interner_layout_newtype_is_opaque_not_zero() {
    // A `newtype` that spells NO representation (`Map` / `Set`, a `type` alias)
    // is a bare `alloc_type` with no `register_record_fields` and no
    // `register_newtype_rep` call — exactly what the resolver emits. It must
    // report unbounded (Opaque), NOT a fabricated 0 (adversarial Finding 1).
    let mut interner = Interner::new();
    let fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let region = alloc_type(&mut interner, "Region");

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    assert!(!layout.is_record(region), "a newtype is not a record");
    let s = type_size(&nom(region.0, vec![]), &layout);
    assert!(!s.is_bounded(), "a newtype must not size to a bounded 0");
    assert_eq!(s.bounded_bytes, 0);
    assert_eq!(s.unbounded[0].reason, UnboundedReason::Opaque);
    assert_eq!(s.unbounded[0].ty, "Region");
}

#[test]
fn interner_layout_fieldless_record_is_bounded_zero() {
    // A declared record with zero fields is still bounded-0 (distinct from the
    // opaque newtype above): `register_record_fields(id, vec![])` marks it.
    let mut interner = Interner::new();
    let fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let rid = alloc_type(&mut interner, "Empty");
    interner.register_record_fields(rid, vec![]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    assert!(layout.is_record(rid));
    let s = type_size(&nom(rid.0, vec![]), &layout);
    assert!(s.is_bounded());
    assert_eq!(s.bounded_bytes, 0);
}

#[test]
fn interner_layout_type_name_round_trips() {
    let mut interner = Interner::new();
    let fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let rid = alloc_type(&mut interner, "Widget");
    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    assert_eq!(layout.type_name(rid), "Widget");
}
#[test]
fn interner_layout_arena_size_end_to_end() {
    // A record of two Ints as the state region + a one-Int frame.
    let mut interner = Interner::new();
    let mut fields = FieldTypeTable::new();
    let payloads = PayloadTypeTable::new();
    let rid = alloc_type(&mut interner, "State");
    let int = int_in(&mut interner);
    let f1 = add_field(&mut interner, &mut fields, "a", int.clone());
    let f2 = add_field(&mut interner, &mut fields, "b", int.clone());
    interner.register_record_fields(rid, vec![f1, f2]);

    let layout = InternerLayout::new(&interner, &fields, &payloads, None);
    let a = arena_size(&[nom(rid.0, vec![])], &[vec![int]], &layout);
    assert_eq!(a.state_bytes, 16);
    assert_eq!(a.call_stack.frame_bytes, 8);
    assert_eq!(a.bounded_bytes(), 24);
    assert!(a.is_bounded());
}
