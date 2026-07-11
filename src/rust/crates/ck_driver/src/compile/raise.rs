//! LC10's driver half — build the [`RaiseFacts`] the lowering pass consumes
//! (`ck_lower` holds no interner; the driver pre-resolves every name-dependent
//! fact, the `VariantFacts` pattern).
//!
//! Three tables ride in one:
//!
//! 1. **The `Panic::raise` ops** — every `Op` resolution in the module's
//!    resolved bodies that [`ck_types::is_raise_op`] recognizes by name.
//! 2. **The may-raise fn set** — the transitive closure, over the module's
//!    resolved reference graph, of fns whose bodies reference a raise op. The
//!    edge relation is "body references `ItemRef::Fn`" — a deliberate
//!    over-approximation of "calls" (a bare fn *reference* is not a value
//!    before LC7, so today every `Fn` reference is a call).
//! 3. **Per-type raise facts** — for every interned type: its global tag
//!    (`TypeId + 1`), its display name (`Parent::Variant` for a variant), the
//!    tag set a `trap` binder of it intercepts (a `data` group matches all
//!    its variants), and its cell value shape: a bare variant / all-bare
//!    group is one immediate word; a monomorphic record of `Int`/`String`
//!    fields gets a declaration-order frame plan (the raise site copies in
//!    and the trap binder copies out under the same plan); anything else —
//!    a mixed-union value (an LC5 frame pointer), a generic parent, a record
//!    outside the law — is [`ErrValueShape::Inexpressible`], an honest error
//!    at the raise/trap site, never a dangling pointer in the cell.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ck_hir::{FnId, Interner, ItemRef, OpId, Resolution, TypeId};
use ck_load::LoadedProject;
use ck_lower::layout::{FieldSlot, RecordLayout, ValueRepr};
use ck_lower::{ErrTypeFacts, ErrValueShape, RaiseFacts, raise_cell};
use ck_resolve::{
    LinkedProject, ProjectEffectTable, ResolvedBody, ResolvedModule, resolve_module_bodies,
};
use ck_types::{FieldTypeTable, Ty};

/// Build the module's [`RaiseFacts`]. Returns an **inert** table (raise
/// lowering stays out of the way, `trap` stays unsupported) when no resolved
/// reference names `Panic::raise` — a program that never raises lowers
/// bit-identically to pre-LC10.
///
/// `closure_may_raise` is the **closure-global** may-raise fn set
/// ([`closure_may_raise`], carried on `ClosureAnalysis`): the per-module
/// closure below cannot see a raise inside a fn from ANOTHER module
/// (`Mailbox::enqueue` called from an app's `main`, `MA3a`), so the global
/// set is unioned in — a cross-module call to a raising fn gets the same
/// post-call cell check a same-module one does, and the raise breaks the
/// caller's stack instead of surfacing only at the entry boundary.
pub(crate) fn build_raise_facts(
    interner: &Interner,
    field_types: &FieldTypeTable,
    resolved: &ResolvedModule,
    closure_may_raise: &HashSet<FnId>,
) -> RaiseFacts {
    let raise_ops = collect_raise_ops(interner, resolved);
    if raise_ops.is_empty() && closure_may_raise.is_empty() {
        return RaiseFacts::default();
    }
    let mut facts = RaiseFacts::new();
    for &op in &raise_ops {
        facts.insert_raise_op(op);
    }
    for f in may_raise_fns(&raise_ops, resolved) {
        facts.insert_may_raise(f);
    }
    for &f in closure_may_raise {
        facts.insert_may_raise(f);
    }
    insert_type_facts(interner, field_types, &mut facts);
    facts
}

/// The **closure-global** may-raise fn set: over EVERY closure module's
/// resolved bodies, seed = fns whose bodies reference `Panic::raise`, closed
/// transitively over the whole closure's "references `ItemRef::Fn`" edge
/// graph ([`may_raise_fns`]'s relation, project-wide — `FnId`s are
/// closure-global, so cross-module edges compose). Computed once per compile
/// (`analyze_closure`) and unioned into every per-module fact table.
pub(crate) fn closure_may_raise(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> HashSet<FnId> {
    let mut edges: HashMap<FnId, Vec<FnId>> = HashMap::new();
    let mut may_raise: HashSet<FnId> = HashSet::new();
    for f in loaded.module_files() {
        let Some(module) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        for (&fn_id, &idx) in &resolved.bodies_by_fn {
            let body = &resolved.bodies[idx];
            let callees = edges.entry(fn_id).or_default();
            for res in body.resolutions.values() {
                match res {
                    Resolution::Op(op) if ck_types::is_raise_op(interner, *op) => {
                        may_raise.insert(fn_id);
                    }
                    Resolution::Item(ItemRef::Fn(callee)) => callees.push(*callee),
                    _ => {}
                }
            }
        }
    }
    // Fixed point: a fn may raise if any fn it references may raise.
    loop {
        let mut grew = false;
        for (&fn_id, callees) in &edges {
            if !may_raise.contains(&fn_id) && callees.iter().any(|c| may_raise.contains(c)) {
                may_raise.insert(fn_id);
                grew = true;
            }
        }
        if !grew {
            return may_raise;
        }
    }
}

/// Every resolved `Op` reference the module makes that is `Panic::raise`
/// (recognized by name, the `TY8d` rule) — across fn bodies, actor slot bodies,
/// and field-default initializers.
fn collect_raise_ops(interner: &Interner, resolved: &ResolvedModule) -> HashSet<OpId> {
    all_bodies(resolved)
        .flat_map(|b| b.resolutions.values())
        .filter_map(|res| match res {
            Resolution::Op(op) if ck_types::is_raise_op(interner, *op) => Some(*op),
            _ => None,
        })
        .collect()
}

/// The transitive may-raise fn set: seed = fns whose bodies reference a raise
/// op; closure over "references `ItemRef::Fn`" edges to a fixed point.
fn may_raise_fns(raise_ops: &HashSet<OpId>, resolved: &ResolvedModule) -> HashSet<FnId> {
    let mut edges: HashMap<FnId, Vec<FnId>> = HashMap::new();
    let mut may_raise: HashSet<FnId> = HashSet::new();
    for (&fn_id, &idx) in &resolved.bodies_by_fn {
        let body = &resolved.bodies[idx];
        let mut callees = Vec::new();
        for res in body.resolutions.values() {
            match res {
                Resolution::Op(op) if raise_ops.contains(op) => {
                    may_raise.insert(fn_id);
                }
                Resolution::Item(ItemRef::Fn(callee)) => callees.push(*callee),
                _ => {}
            }
        }
        edges.insert(fn_id, callees);
    }
    // Fixed point: a fn may raise if any fn it references may raise.
    loop {
        let mut grew = false;
        for (&fn_id, callees) in &edges {
            if !may_raise.contains(&fn_id) && callees.iter().any(|c| may_raise.contains(c)) {
                may_raise.insert(fn_id);
                grew = true;
            }
        }
        if !grew {
            return may_raise;
        }
    }
}

/// Every resolved body the module carries: fn bodies, actor slot bodies, and
/// field-default initializers.
fn all_bodies(resolved: &ResolvedModule) -> impl Iterator<Item = &ResolvedBody> {
    resolved
        .bodies
        .iter()
        .chain(resolved.slot_bodies.values())
        .chain(resolved.field_defaults.values())
}

/// Record every interned type's raise facts (tag / name / trap tag set /
/// cell value shape).
fn insert_type_facts(interner: &Interner, field_types: &FieldTypeTable, facts: &mut RaiseFacts) {
    // Variants of a mixed (payload-carrying) union are LC5 frame pointers —
    // inexpressible in the cell (the frame dies with the raising frame).
    let mut mixed_members: HashSet<TypeId> = HashSet::new();
    for (vid, _) in interner.variant_tags() {
        if let Some(parent) = interner.variant_parent(vid)
            && let Some(info) = interner.data_info(parent)
            && info.variants.iter().any(|v| v.payload_arity > 0)
        {
            mixed_members.insert(vid);
            mixed_members.insert(parent);
        }
    }
    for id in interner.type_ids() {
        let tag = global_tag(id);
        let name = display_name(interner, id);
        let (match_tags, shape) = type_shape(interner, field_types, id, &mixed_members);
        facts.insert_type(
            id,
            ErrTypeFacts {
                tag,
                name: name.into_boxed_str(),
                match_tags,
                shape,
            },
        );
    }
}

/// The type's global runtime tag: `TypeId + 1` (`0` is the cell's "clear").
fn global_tag(id: TypeId) -> i64 {
    i64::from(id.0) + 1
}

/// The type's display name. A variant's `TypeData` name is already the
/// qualified `Parent::Variant` (allocated that way by the resolver), so the
/// interned name is used verbatim for every kind.
fn display_name(interner: &Interner, id: TypeId) -> String {
    interner.resolve(interner.type_data(id).name).to_owned()
}

/// One type's trap tag set + cell value shape.
fn type_shape(
    interner: &Interner,
    field_types: &FieldTypeTable,
    id: TypeId,
    mixed_members: &HashSet<TypeId>,
) -> (Vec<i64>, ErrValueShape) {
    if mixed_members.contains(&id) {
        // A mixed union / its variants: value = frame pointer, inexpressible.
        let tags = group_tags(interner, id);
        return (tags, ErrValueShape::Inexpressible);
    }
    if let Some(info) = interner.data_info(id) {
        // An all-bare `data` group: a binder of the group type matches every
        // variant; a group VALUE is one immediate tag word.
        let tags = info
            .variants
            .iter()
            .map(|v| global_tag(v.type_id))
            .collect();
        return (tags, ErrValueShape::Word);
    }
    if interner.variant_parent(id).is_some() {
        // A bare variant of an all-bare union: one immediate word.
        return (vec![global_tag(id)], ErrValueShape::Word);
    }
    if interner.is_record(id) && interner.generic_params(id).is_empty() {
        let shape = record_plan(interner, field_types, id)
            .map_or(ErrValueShape::Inexpressible, ErrValueShape::Record);
        return (vec![global_tag(id)], shape);
    }
    (vec![global_tag(id)], ErrValueShape::Inexpressible)
}

/// A `data` group's member tags (itself when it has no `data_info`).
fn group_tags(interner: &Interner, id: TypeId) -> Vec<i64> {
    match interner.data_info(id) {
        Some(info) => info
            .variants
            .iter()
            .map(|v| global_tag(v.type_id))
            .collect(),
        None => vec![global_tag(id)],
    }
}

/// Plan a monomorphic record's declaration-order frame for the raise cell:
/// `Int` / `String` fields only, total width within the cell's payload area.
/// `None` (→ inexpressible) for anything outside that law.
fn record_plan(
    interner: &Interner,
    field_types: &FieldTypeTable,
    id: TypeId,
) -> Option<Rc<RecordLayout>> {
    let mut fields = Vec::new();
    let mut cursor: u32 = 0;
    for &fid in interner.record_fields(id) {
        let field_ty = field_types.type_of(fid)?;
        let repr = if ck_types::is_word_int_ty(field_ty, interner) {
            ValueRepr::Int
        } else {
            match field_ty {
                Ty::String | Ty::EmptyString => ValueRepr::Str,
                _ => return None,
            }
        };
        fields.push(FieldSlot {
            name: interner.field_data(fid).name,
            offset: cursor,
            repr,
        });
        cursor += repr.byte_width();
    }
    if cursor > raise_cell::PAYLOAD_WORDS * 8 {
        return None;
    }
    Some(Rc::new(RecordLayout {
        fields,
        size: cursor,
    }))
}
