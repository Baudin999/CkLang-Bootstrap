//! Unit tests for the HIR interner and module scope. Kept in a sibling
//! module so `lib.rs` stays under architectural rule R3's file line-count cap.

use super::*;
use ck_span::{BytePos, FileId};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

#[test]
fn intern_dedups_equal_text() {
    let mut i = Interner::new();
    let a = i.intern("checkout");
    let b = i.intern("checkout");
    let c = i.intern("refund");
    assert_eq!(a, b, "equal text must share one Symbol");
    assert_ne!(a, c, "distinct text must get distinct Symbols");
    assert_eq!(i.resolve(a), "checkout");
    assert_eq!(i.resolve(c), "refund");
}

#[test]
fn arenas_allocate_distinct_handles_and_round_trip() {
    let mut i = Interner::new();
    let f = i.intern("f");
    let g = i.intern("g");
    let f1 = i.alloc_fn(FnData {
        name: f,
        span: span(0, 1),
        kind: FnKind::Regular,
    });
    let f2 = i.alloc_fn(FnData {
        name: g,
        span: span(2, 3),
        kind: FnKind::Regular,
    });
    assert_ne!(f1, f2);
    assert_eq!(i.fn_data(f1).name, f);
    assert_eq!(i.fn_data(f2).span, span(2, 3));
}

#[test]
fn effect_and_op_arenas_round_trip_with_back_pointer() {
    let mut i = Interner::new();
    let log = i.intern("Log");
    let eid = i.alloc_effect(EffectData {
        name: log,
        span: span(0, 3),
    });
    let info = i.intern("info");
    let oid = i.alloc_op(OpData {
        name: info,
        span: span(10, 14),
        effect: eid,
    });
    assert_eq!(i.effect_data(eid).name, log);
    assert_eq!(i.op_data(oid).name, info);
    assert_eq!(
        i.op_data(oid).effect,
        eid,
        "op carries its parent effect handle"
    );
}

#[test]
fn scope_inserts_and_looks_up() {
    let mut i = Interner::new();
    let mname = i.intern("Orders");
    let m = i.alloc_module(ModuleData {
        name: mname,
        span: span(0, 6),
    });
    let name = i.intern("checkout");
    let fid = i.alloc_fn(FnData {
        name,
        span: span(10, 18),
        kind: FnKind::Regular,
    });
    let mut scope = ModuleScope::new(m);
    let entry = SymbolEntry {
        name,
        name_span: span(10, 18),
        item: ItemRef::Fn(fid),
        vis: Visibility::Public,
        has_header: true,
        has_impl: false,
    };
    assert!(scope.insert(entry).is_ok());
    assert_eq!(scope.len(), 1);
    assert_eq!(scope.lookup(name).expect("bound").item, ItemRef::Fn(fid));
}

#[test]
fn duplicate_name_conflicts_regardless_of_kind() {
    // Flat namespace: a `type` and a `fn` sharing a name collide.
    let mut i = Interner::new();
    let mname = i.intern("M");
    let m = i.alloc_module(ModuleData {
        name: mname,
        span: span(0, 1),
    });
    let order = i.intern("Order");
    let tid = i.alloc_type(TypeData {
        name: order,
        span: span(0, 5),
    });
    let fid = i.alloc_fn(FnData {
        name: order,
        span: span(20, 25),
        kind: FnKind::Regular,
    });
    let mut scope = ModuleScope::new(m);
    scope
        .insert(SymbolEntry {
            name: order,
            name_span: span(0, 5),
            item: ItemRef::Type(tid),
            vis: Visibility::Public,
            has_header: true,
            has_impl: false,
        })
        .expect("first insert ok");
    let conflict = scope
        .insert(SymbolEntry {
            name: order,
            name_span: span(20, 25),
            item: ItemRef::Fn(fid),
            vis: Visibility::Private,
            has_header: false,
            has_impl: true,
        })
        .expect_err("second insert must conflict");
    assert_eq!(conflict.existing_kind, "type");
    assert_eq!(conflict.existing_span, span(0, 5));
}

#[test]
fn header_impl_merge_flips_has_impl() {
    // The resolver merges a header declaration with its impl by name via
    // lookup_mut, not by re-inserting (which would conflict).
    let mut i = Interner::new();
    let mname = i.intern("M");
    let m = i.alloc_module(ModuleData {
        name: mname,
        span: span(0, 1),
    });
    let name = i.intern("checkout");
    let fid = i.alloc_fn(FnData {
        name,
        span: span(0, 8),
        kind: FnKind::Regular,
    });
    let mut scope = ModuleScope::new(m);
    scope
        .insert(SymbolEntry {
            name,
            name_span: span(0, 8),
            item: ItemRef::Fn(fid),
            vis: Visibility::Public,
            has_header: true,
            has_impl: false,
        })
        .expect("header insert ok");
    scope.lookup_mut(name).expect("present").has_impl = true;
    let merged = scope.lookup(name).expect("present");
    assert!(merged.has_header && merged.has_impl);
}

#[test]
fn module_handle_is_retained() {
    let mut i = Interner::new();
    let mname = i.intern("M");
    let m = i.alloc_module(ModuleData {
        name: mname,
        span: span(0, 1),
    });
    let scope = ModuleScope::new(m);
    assert_eq!(scope.module(), m);
    assert!(scope.is_empty());
}

#[test]
fn field_arena_round_trips_and_side_tables_key_by_owner() {
    let mut i = Interner::new();
    // A record `Event composes Timestamped { name: String }` and a trait
    // `Timestamped { at: Instant }`, collected the way N1 does.
    let (event_n, name_n, ts_n, at_n) = (
        i.intern("Event"),
        i.intern("name"),
        i.intern("Timestamped"),
        i.intern("at"),
    );
    let event = i.alloc_type(TypeData {
        name: event_n,
        span: span(0, 5),
    });
    let name_field = i.alloc_field(FieldData {
        name: name_n,
        span: span(10, 14),
        has_default: false,
    });
    let ts = i.alloc_trait(TraitData {
        name: ts_n,
        span: span(20, 31),
    });
    let at_field = i.alloc_field(FieldData {
        name: at_n,
        span: span(40, 42),
        has_default: false,
    });
    assert_ne!(name_field, at_field, "distinct fields get distinct handles");
    assert_eq!(i.field_data(name_field).name, name_n);

    i.register_record_fields(event, vec![name_field]);
    i.register_trait_fields(ts, vec![at_field]);
    i.register_composed_traits(event, vec![ts_n]);

    assert_eq!(i.record_fields(event), [name_field]);
    assert_eq!(i.trait_fields(ts), [at_field]);
    assert_eq!(i.composed_traits(event), [ts_n]);
}

#[test]
fn empty_field_sets_stay_sparse() {
    let mut i = Interner::new();
    let (unit_n, bare_n) = (i.intern("Unit"), i.intern("Bare"));
    let unit = i.alloc_type(TypeData {
        name: unit_n,
        span: span(0, 4),
    });
    let bare = i.alloc_trait(TraitData {
        name: bare_n,
        span: span(5, 9),
    });
    // A fieldless record / method-only trait / composes-nothing type register
    // nothing — the queries return empty, never panic.
    i.register_record_fields(unit, vec![]);
    i.register_trait_fields(bare, vec![]);
    i.register_composed_traits(unit, vec![]);
    assert!(i.record_fields(unit).is_empty());
    assert!(i.trait_fields(bare).is_empty());
    assert!(i.composed_traits(unit).is_empty());
    // ...but a fieldless record is still recognisable AS a record: the sparse
    // field table stays empty while `is_record` reports true (the distinguisher
    // that keeps a newtype/alias from masquerading as an empty record).
    assert!(i.is_record(unit), "a fieldless record is still a record");
}

#[test]
fn is_record_tells_records_from_bare_nominals() {
    let mut i = Interner::new();
    let (rec_n, opaque_n) = (i.intern("Point"), i.intern("Region"));
    let rec = i.alloc_type(TypeData {
        name: rec_n,
        span: span(0, 5),
    });
    // A bare `alloc_type` with no record-field registration models a `newtype`
    // / `type` alias — allocated, but never declared a record.
    let opaque = i.alloc_type(TypeData {
        name: opaque_n,
        span: span(6, 12),
    });
    let x = i.intern("x");
    let f = i.alloc_field(FieldData {
        name: x,
        span: span(0, 1),
        has_default: false,
    });
    i.register_record_fields(rec, vec![f]);
    assert!(i.is_record(rec), "a declared record is a record");
    assert!(
        !i.is_record(opaque),
        "a bare nominal (newtype/alias) is not a record"
    );
}
