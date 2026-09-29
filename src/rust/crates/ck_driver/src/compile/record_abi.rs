//! FC-a — the record value-type ABI resolver (`plan_values_02.md` §4/§4a).
//!
//! One generic, **recursive** `Ty::Nominal → Arc<RecordLayout>` law, built where
//! the names live (the driver holds the `interner` + `field_types`; `ck_lower`
//! holds neither — the `VariantFacts` / `RaiseFacts` pattern). A record's
//! crossing shape is its fields' ordered word sequence: a scalar leaf field
//! takes its `LeafReprs` repr (the same [`scalar_repr`] law the pass uses for a
//! constructed literal, so the two layouts are byte-identical), a `String`
//! field its `(position, len)` pair, and a **nested record** field its own
//! flattened slots — recursively (owner decision 3). Selection is on the
//! `TypeId`'s shape, never a type name.
//!
//! The result is a [`RecordLayouts`] table keyed by `TypeId`, threaded to the
//! pass + codegen exactly as the [`LeafReprs`](ck_hir::LeafReprs) snapshot is —
//! so a record's caller-side flatten and callee-side repack read one shared
//! layout and agree by construction.

use std::collections::HashSet;
use std::sync::Arc;

use ck_hir::{Interner, TypeId};
use ck_lower::layout::{Crossing, FieldSlot, RecordLayout, RecordLayouts, ValueRepr, scalar_repr};
use ck_types::{FieldTypeTable, Ty};

/// Build the whole **value-type ABI table** every entry path (the `fn main`
/// body and its discovered callees alike) lowers + emits under: FC-a's record
/// frames ([`build_record_layouts`]) merged with FC-b's mixed-union
/// tagged-record frames ([`super::maps::build_union_layouts`]), both keyed by
/// `TypeId` in one table. One builder, called from every entry path, so a
/// caller's flatten and a callee's repack read the same layout — the corpus's
/// `bump` callee and its `main` caller must agree, and this is where.
pub(crate) fn build_abi_layouts(interner: &Interner, tables: &super::Tables) -> RecordLayouts {
    let mut layouts = build_record_layouts(interner, &tables.field_types);
    layouts.extend(super::maps::build_union_layouts(
        interner,
        &tables.payload_types,
        &tables.field_types,
    ));
    layouts
}

/// Build the program's record value-type ABI table: every monomorphic record
/// [`TypeId`] whose fields are all in the value-type law resolves to its
/// flattened crossing [`RecordLayout`]. A record with a field outside the law
/// (a `List`, a union, an unresolved type) gets **no row** — codegen then
/// crosses it as a single row-less word, never a guessed layout.
pub(crate) fn build_record_layouts(
    interner: &Interner,
    field_types: &FieldTypeTable,
) -> RecordLayouts {
    let mut out = RecordLayouts::new();
    for id in interner.type_ids() {
        // A generic record participates iff its FIELDS are all concrete — the
        // phantom-parameter case (`ActorRef<T> = { id: ActorId }`): a type
        // parameter that names no field changes no word, so the layout law is
        // the fields' shapes, never the parameter list. A genuinely generic
        // record (a `Var`-typed field) still resolves `None` and gets no row.
        if interner.is_record(id) {
            let mut visiting = HashSet::new();
            if let Some(layout) = resolve_record(interner, field_types, id, &mut visiting) {
                out.insert(id, layout);
            }
            continue;
        }
        let mut visiting = HashSet::new();
        if let Some(layout) = resolve_newtype_rep(interner, field_types, id, &mut visiting) {
            out.insert(id, layout);
        }
    }
    out
}

/// Resolve one `newtype`'s **declared representation** to the flat word
/// sequence its values are ([`Crossing::Flat`]) — `Types.ck`'s
/// `newtype String<size: Size> = (| position: usize, len: usize |)` resolving
/// to two `usize` slots, and `newtype List<T, size: Size> = (| … |)` to the
/// same two for the same reason. The components come from the interner's
/// `newtype_rep` roster — the identical table the checker types `.value` off
/// (`ck_types::field_access`) — so the declaration is read once and the front
/// end and the back end cannot disagree about it.
///
/// `None` for a newtype with no registered rep (`Map`/`Set`, declared with a
/// `composes` clause and no `=`) and for a **scalar**-rep newtype
/// (`newtype Money<c> = i64`), whose one machine word is already carried by
/// `leaf_reprs` — a second row would be a second answer to a settled question.
fn resolve_newtype_rep(
    interner: &Interner,
    field_types: &FieldTypeTable,
    id: TypeId,
    visiting: &mut HashSet<TypeId>,
) -> Option<Arc<RecordLayout>> {
    if interner.leaf_repr(id).is_some() {
        return None;
    }
    let components = interner.newtype_rep(id);
    if components.is_empty() {
        return None;
    }
    if !visiting.insert(id) {
        return None;
    }
    let mut fields = Vec::with_capacity(components.len());
    let mut cursor: u32 = 0;
    for &fid in components {
        let component_ty = field_types.type_of(fid)?;
        let repr = field_repr(interner, field_types, component_ty, visiting)?;
        let width = repr.byte_width();
        fields.push(FieldSlot {
            name: interner.field_data(fid).name,
            offset: cursor,
            repr,
            ty: Some(component_ty.clone()),
        });
        cursor += width;
    }
    visiting.remove(&id);
    Some(Arc::new(RecordLayout {
        fields,
        size: cursor,
        crossing: Crossing::Flat,
    }))
}

/// Resolve one record `TypeId` to its flattened layout, in declaration/field
/// order: each field takes the next contiguous slot (offset = the running byte
/// sum of the widths before it). `None` when any field is outside the value
/// law, or on a self-referential cycle (impossible in a bounded language, but
/// the `visiting` set keeps the recursion total). `pub(crate)` so the raise
/// cell's `record_plan` consumes this one resolver rather than a second,
/// narrower copy.
pub(crate) fn resolve_record(
    interner: &Interner,
    field_types: &FieldTypeTable,
    id: TypeId,
    visiting: &mut HashSet<TypeId>,
) -> Option<Arc<RecordLayout>> {
    if !visiting.insert(id) {
        return None;
    }
    let mut fields = Vec::new();
    let mut cursor: u32 = 0;
    for &fid in interner.record_fields(id) {
        let field_ty = field_types.type_of(fid)?;
        let repr = field_repr(interner, field_types, field_ty, visiting)?;
        let width = repr.byte_width();
        fields.push(FieldSlot {
            name: interner.field_data(fid).name,
            offset: cursor,
            repr,
            ty: Some(field_ty.clone()),
        });
        cursor += width;
    }
    visiting.remove(&id);
    Some(Arc::new(RecordLayout {
        fields,
        size: cursor,
        crossing: Crossing::ByRef,
    }))
}

/// The value-type [`ValueRepr`] a turbofish `T` lowers to — a scalar leaf, a
/// `String` `(ptr, len)` pair, or a record's flattened frame — or `None` when
/// `T` is outside the value law (a cross-module-unresolved nominal, a `List`, …).
/// The FS4 machine-op width path ([`super::fn_main::collect_mem_types`]) consults
/// its [`ValueRepr::word_count`] to REFUSE a multi-word `T` through the one-word
/// `Floor::{load,store}` leaves (a `Region` is two words; persisting it needs
/// `Alloc::write::<R>` — `plan_handles.md`). Selection is on the layout's shape,
/// never a type name.
pub(crate) fn value_repr_of(
    interner: &Interner,
    field_types: &FieldTypeTable,
    ty: &Ty,
) -> Option<ValueRepr> {
    let mut visiting = HashSet::new();
    field_repr(interner, field_types, ty, &mut visiting)
}

/// One field's word shape: a scalar leaf takes its `(float, size)` repr (the
/// shared [`scalar_repr`] law), a `String` its `(position, len)` pair, a nested
/// record its own flattened slots (recurse). Anything else is outside the law.
fn field_repr(
    interner: &Interner,
    field_types: &FieldTypeTable,
    field_ty: &Ty,
    visiting: &mut HashSet<TypeId>,
) -> Option<ValueRepr> {
    // A **tuple** field is an unnamed record over its ordered components (the
    // tuple discipline, `plan_values_02.md` §2a): it flattens by the SAME
    // positional law [`resolve_record`] uses for named fields, with the
    // components standing in for declared fields and the never-read placeholder
    // `Symbol(0)` for slot names (a tuple is addressed positionally). Recursing
    // on `field_repr` reuses every component rule (a scalar its width, a
    // `String` its pair, a nested record / tuple its own slots). A named tuple
    // (`Ty::NamedTuple`, T-3) flattens identically — labels are naming, layout
    // is positional — so both spellings project their component types here.
    let tuple_components: Option<Vec<&Ty>> = match field_ty {
        Ty::Tuple(components) => Some(components.iter().collect()),
        Ty::NamedTuple(components) => Some(components.iter().map(|(_, c)| c).collect()),
        _ => None,
    };
    if let Some(components) = tuple_components {
        let mut fields = Vec::with_capacity(components.len());
        let mut cursor: u32 = 0;
        for comp in components {
            let repr = field_repr(interner, field_types, comp, visiting)?;
            let width = repr.byte_width();
            fields.push(FieldSlot {
                name: ck_hir::Symbol(0),
                offset: cursor,
                repr,
                ty: Some((*comp).clone()),
            });
            cursor += width;
        }
        return Some(ValueRepr::Record(Arc::new(RecordLayout {
            fields,
            size: cursor,
            crossing: Crossing::ByValue,
        })));
    }
    // An **all-bare or-union** field (`Type: AddressType` where every member
    // is a payload-free variant) is ONE immediate tag word — the P2.3 repr,
    // `docs/lowering.md` LC5's `FieldRepr::Variant` case. Shape-selected (all
    // members bare variants), never a name. A union with ANY payload variant
    // keeps NO row — the LC5 scope-out holds (a mixed-union value in a record
    // field would alias its frame pointer).
    if let Ty::Union(members) = field_ty
        && !members.is_empty()
        && members.iter().all(|m| is_bare_variant(interner, m))
    {
        return Some(ValueRepr::Variant);
    }
    if let Ty::Nominal { id, args } = field_ty {
        // A **`newtype`** field is its declared representation's words, held
        // flat — a `String<N>` field the `(position, len)` pair its `Types.ck`
        // declaration spells, a `List<T, N>` field the same two for the same
        // reason. Checked first: a `newtype` is a generic nominal, so it would
        // otherwise fall through the args-empty guard below.
        if let Some(layout) = resolve_newtype_rep(interner, field_types, *id, visiting) {
            return Some(ValueRepr::Flat(layout));
        }
        if args.is_empty()
            && let Some(leaf) = interner.leaf_repr(*id)
        {
            return Some(scalar_repr(leaf));
        }
        // A nested record field flattens to its own slots — including the
        // phantom-parameter case (`ActorRef<T> = { id: ActorId }` as a
        // message field): the layout law is the FIELDS' shapes, never the
        // parameter list, and `resolve_record` self-guards — a genuinely
        // generic record's `Var`-typed field yields no repr, so it still
        // resolves `None` honestly.
        if interner.is_record(*id) {
            return resolve_record(interner, field_types, *id, visiting).map(ValueRepr::Record);
        }
    }
    None
}

/// Whether a union member is a **bare** (payload-free) `data` variant — the
/// per-member test of the all-bare-union field arm above: a registered variant
/// nominal whose `payload_arity` is 0. Structural (the interner's variant
/// roster), never a name probe.
fn is_bare_variant(interner: &Interner, member: &Ty) -> bool {
    let Ty::Nominal { id, .. } = member else {
        return false;
    };
    let Some(parent) = interner.variant_parent(*id) else {
        return false;
    };
    interner
        .data_info(parent)
        .and_then(|info| info.variants.iter().find(|v| v.type_id == *id))
        .is_some_and(|v| v.payload_arity == 0)
}
