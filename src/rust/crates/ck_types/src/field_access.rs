//! `record.field` access typing — the read-only half of `TY4c`'s field surface.
//!
//! The body walker ([`crate::check`]) synthesizes a `FieldAccess`'s receiver,
//! then hands the receiver type here to resolve the accessed field. Pure lookup
//! over the project-global side-tables (no mutation, no diagnostics), split out
//! of the walker so [`crate::check`] stays under the R3 file-line cap.
//!
//! Resolution mirrors the [TY4 design](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#trait-field-access-is-typed-by-the-manifest-bound):
//! - a concrete [`Ty::Nominal`] — the record's own field, else a field a trait
//!   it `composes` contributes;
//! - a [`Ty::Var`] under a `where T is Trait` bound — a field the bound trait
//!   contributes (`e.hint` typed by `where E is Error`). The bound IS the
//!   manifest information that makes the trait's field set visible.
//!
//! A field resolving to none of these is [`Ty::Unknown`] (fail-soft — the
//! no-such-field diagnostic `E0718` is TY6's, not `TY4c`'s).

use ck_hir::{FieldId, Interner, ItemRef, ModuleScope, Symbol, TraitId, TypeId};

use crate::fields::FieldTypeTable;
use crate::predicate::{Predicate, PredicateBound};
use crate::{Ty, TypeVarId};

/// Type a `receiver.field` access from the already-synthesized receiver type.
/// Returns the field's lifted type, or [`Ty::Unknown`] when `field_name`
/// resolves to no field reachable from `recv_ty`.
#[must_use]
pub(crate) fn field_type_of(
    recv_ty: &Ty,
    field_name: Symbol,
    scope: &ModuleScope,
    field_types: &FieldTypeTable,
    caller_predicates: &[Predicate],
    interner: &Interner,
) -> Ty {
    match recv_ty {
        Ty::Nominal { id, .. } => {
            field_in_record(*id, field_name, scope, field_types, interner).unwrap_or(Ty::Unknown)
        }
        Ty::Var(var) => {
            field_in_bound_traits(*var, field_name, caller_predicates, field_types, interner)
                .unwrap_or(Ty::Unknown)
        }
        _ => Ty::Unknown,
    }
}

/// Resolve `name` against a concrete record `type_id`: its own body fields
/// first, then the fields contributed by each trait it `composes` (resolved by
/// head name against module scope).
fn field_in_record(
    type_id: TypeId,
    name: Symbol,
    scope: &ModuleScope,
    field_types: &FieldTypeTable,
    interner: &Interner,
) -> Option<Ty> {
    if let Some(ty) = field_in_set(interner.record_fields(type_id), name, field_types, interner) {
        return Some(ty);
    }
    for trait_sym in interner.composed_traits(type_id) {
        if let Some(trait_id) = resolve_trait_name(*trait_sym, scope)
            && let Some(ty) =
                field_in_set(interner.trait_fields(trait_id), name, field_types, interner)
        {
            return Some(ty);
        }
    }
    None
}

/// Resolve `name` against the traits a symbolic `var` is bound to by the
/// enclosing fn's `where`-clause — the `where E is Error { e.hint }` case.
fn field_in_bound_traits(
    var: TypeVarId,
    name: Symbol,
    caller_predicates: &[Predicate],
    field_types: &FieldTypeTable,
    interner: &Interner,
) -> Option<Ty> {
    for pred in caller_predicates {
        if pred.var == var
            && let PredicateBound::Trait(trait_id) = pred.bound
            && let Some(ty) =
                field_in_set(interner.trait_fields(trait_id), name, field_types, interner)
        {
            return Some(ty);
        }
    }
    None
}

/// Find `name` in a field-id list and return its lifted type from the
/// project-global [`FieldTypeTable`]. A collected field whose type the table has
/// no entry for (an unsupported type-shape lift) reads `None`.
fn field_in_set(
    field_ids: &[FieldId],
    name: Symbol,
    field_types: &FieldTypeTable,
    interner: &Interner,
) -> Option<Ty> {
    for field_id in field_ids {
        if interner.field_data(*field_id).name == name {
            return field_types.type_of(*field_id).cloned();
        }
    }
    None
}

/// Resolve an interned trait **head name** to its [`TraitId`] via module scope.
/// `None` for a name that resolves to a non-trait or to nothing (fail-soft,
/// mirroring the lift's unknown-head handling).
fn resolve_trait_name(sym: Symbol, scope: &ModuleScope) -> Option<TraitId> {
    match scope.lookup(sym)?.item {
        ItemRef::Trait(id) => Some(id),
        _ => None,
    }
}
