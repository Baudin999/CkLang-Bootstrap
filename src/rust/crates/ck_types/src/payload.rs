//! Variant-payload type cache — `TY7`'s binder-typing support.
//!
//! A `match m { Maybe::Some(s) -> … }` pattern binds `s` to the variant's
//! payload type, instantiated with the scrutinee's type arguments
//! (`m: Maybe<Int>` ⇒ `s: Int`). This module front-loads the per-variant
//! payload-type lift that N1 and [`crate::lift::expand_data_type`] deferred: one
//! pass over every `data` declaration lifts each variant's **positional**
//! payload types into a [`TypeId`]-keyed table (a sibling of
//! [`crate::build_field_types`]), and [`PayloadTypeTable::instantiate`]
//! substitutes the scrutinee's args at the pattern site.
//!
//! **Positional generic encoding.** A `data` type has no globally-canonical
//! `TypeVarId`s (only `fn` signatures allocate them, slice TY3), so the parent's
//! generic params are encoded by **position**: a payload that names the i-th
//! parent param lifts to `Ty::Var(TypeVarId(i))`, and `instantiate` rewrites
//! `Var(i)` to the scrutinee's i-th type argument. Every payload var is
//! substituted at the use site, so these positional vars never escape into the
//! general type space (where they could alias a signature's vars).
//!
//! Named-payload variants (`Auth { reason, attempts }`) store nothing here —
//! their binder typing is record-destructuring, a later concern; a binder over
//! one reads `Unknown`, exactly as before.

use std::collections::HashMap;

use ck_hir::{Interner, ItemRef, ModuleScope, TypeId};
use ck_resolve::ProjectModuleTable;
use ck_syntax::{DataDecl, DeclHead, child_nodes};

use crate::lift::{GenericParam, lift_required_type_ref};
use crate::{Ty, TypeVarId};

/// The project-global variant-payload cache: each payload-bearing variant's
/// positional payload types (with the parent's generic params encoded as
/// positional `Ty::Var`s), keyed by the variant's [`TypeId`]. Read-only after
/// [`build_payload_types`]; the match-pattern binder typing looks up.
#[derive(Default, Debug)]
pub struct PayloadTypeTable {
    positional: HashMap<TypeId, Vec<Ty>>,
}

impl PayloadTypeTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The payload types of `variant`, **instantiated** with `args` (the
    /// scrutinee's type arguments): each positional `Ty::Var(i)` becomes
    /// `args[i]`, or [`Ty::Unknown`] when `i` is out of range (an arity
    /// mismatch — fail-soft, no panic). `None` when the variant has no cached
    /// positional payload (a payload-free or named-payload variant, or one from
    /// an uncollected `data`); the caller leaves its binders at `Unknown`.
    #[must_use]
    pub fn instantiate(&self, variant: TypeId, args: &[Ty]) -> Option<Vec<Ty>> {
        let payloads = self.positional.get(&variant)?;
        Some(payloads.iter().map(|p| subst(p, args)).collect())
    }

    /// Whether `variant` carries a positional payload — i.e. a **called**
    /// construction of it is constructor-typed ([`crate::variant_ctor`]). A
    /// payload-free or named-payload variant answers `false` and keeps the
    /// bare-value reference path.
    #[must_use]
    pub fn carries_payload(&self, variant: TypeId) -> bool {
        self.positional.contains_key(&variant)
    }

    /// Every positional payload type this table holds — the **declared type
    /// applications** of every payload-bearing `data` variant in the project,
    /// un-instantiated (a payload naming the parent's i-th generic param is the
    /// positional `Ty::Var(i)` this table stores, and prices as the honest
    /// `GenericParam` unbounded).
    ///
    /// Order caveat: [`crate::FieldTypeTable::declared_types`]'s, verbatim.
    pub fn declared_types(&self) -> impl Iterator<Item = &Ty> {
        self.positional.values().flatten()
    }

    /// Number of payload-bearing variants cached.
    #[must_use]
    pub fn len(&self) -> usize {
        self.positional.len()
    }

    /// Whether the cache holds no variant payloads.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.positional.is_empty()
    }

    /// Insert one variant's positional payload types directly. Test-only: the
    /// `arena_size` adapter tests populate a table without a full CST/resolve
    /// pass (the real builder is [`build_payload_types`]).
    #[cfg(test)]
    pub(crate) fn insert_for_test(&mut self, variant: TypeId, tys: Vec<Ty>) {
        self.positional.insert(variant, tys);
    }
}

/// Lift every `data` variant's positional payload types into a
/// [`PayloadTypeTable`]. Mirrors [`crate::build_field_types`]: one pass over all
/// pages, each variant's payload types resolved against its own module scope,
/// with the parent `data`'s generic params encoded positionally so a payload
/// naming a parent param lifts to `Ty::Var(TypeVarId(i))`.
#[must_use]
pub fn build_payload_types<'a>(
    pages: impl IntoIterator<Item = crate::signature::ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> PayloadTypeTable {
    let mut table = PayloadTypeTable::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            if let Some(DeclHead::Data(data)) = DeclHead::from_node(node) {
                collect_payload_types(data, page.src, scope, interner, &mut table);
            }
        }
    }
    table
}

/// Collect one `data` declaration's positional variant payloads. The parent's
/// generic-param name tokens are encoded positionally (`Ty::Var(TypeVarId(i))`),
/// and the interner's declaration-order [`ck_hir::VariantInfo`] list supplies
/// each variant's [`TypeId`] (zipped with the CST variants, the same in-order
/// pairing [`crate::build_field_types`] uses for record fields).
fn collect_payload_types(
    data: DataDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut PayloadTypeTable,
) {
    let Some(parent) = data_parent(data, src, scope, interner) else {
        return;
    };
    // The parent's generic params, encoded by position so a payload naming the
    // i-th param lifts to `Ty::Var(TypeVarId(i))` — substituted at the use site.
    let binders: Vec<GenericParam> = data
        .generic_param_names()
        .enumerate()
        .map(|(i, tok)| {
            GenericParam::ty(
                interner.intern(tok.text(src)),
                TypeVarId(u32::try_from(i).expect("ck_types: > u32::MAX generic params")),
                tok.span,
            )
        })
        .collect();
    // Declaration-order variant `TypeId`s, materialized before the lift loop so
    // the `&Interner` borrow ends before `lift_required_type_ref` takes `&mut`.
    let Some(info) = interner.data_info(parent) else {
        return;
    };
    let variant_ids: Vec<TypeId> = info.variants.iter().map(|v| v.type_id).collect();
    for (vid, variant) in variant_ids.into_iter().zip(data.variants()) {
        let tys: Vec<Ty> = variant
            .positional_payload_types()
            .map(|tref| lift_required_type_ref(tref, src, scope, interner, &binders))
            .collect();
        if !tys.is_empty() {
            table.positional.insert(vid, tys);
        }
    }
}

/// Resolve a `data` declaration's own [`TypeId`] through module scope (its name
/// must resolve to a type item). `None` for a malformed / unresolved name.
fn data_parent(
    data: DataDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<TypeId> {
    let sym = interner.intern(data.name()?.text(src));
    match scope.lookup(sym)?.item {
        ItemRef::Type(id) => Some(id),
        _ => None,
    }
}

/// Substitute the positional payload encoding: a `Ty::Var(TypeVarId(i))` becomes
/// `args[i]` (or `Unknown` out of range); composites recurse. The dual of the
/// lift that produced the positional vars.
fn subst(ty: &Ty, args: &[Ty]) -> Ty {
    match ty {
        Ty::Var(v) => args.get(v.0 as usize).cloned().unwrap_or(Ty::Unknown),
        Ty::Nominal { id, args: nargs } => {
            Ty::nominal(*id, nargs.iter().map(|a| subst(a, args)).collect())
        }
        Ty::Union(members) => Ty::union(members.iter().map(|m| subst(m, args))),
        Ty::Fn { params, ret } => Ty::Fn {
            params: params.iter().map(|p| subst(p, args)).collect(),
            ret: Box::new(subst(ret, args)),
        },
        Ty::Value { name, ty, value } => Ty::Value {
            name: *name,
            ty: Box::new(subst(ty, args)),
            value: value.clone(),
        },
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::TypeId;

    fn int() -> Ty {
        // A fabricated leaf nominal — substitution treats every nominal alike.
        Ty::nominal(TypeId(90), vec![])
    }

    #[test]
    fn subst_replaces_a_positional_var_with_its_argument() {
        // payload `T` (Var 0) instantiated with [Int] ⇒ Int.
        assert_eq!(subst(&Ty::Var(TypeVarId(0)), &[int()]), int());
    }

    #[test]
    fn subst_recurses_into_a_nominal_argument() {
        // payload `List<T>` (Var 0 nested) with [Int] ⇒ List<Int>.
        let list_of_var = Ty::nominal(TypeId(9), vec![Ty::Var(TypeVarId(0))]);
        assert_eq!(
            subst(&list_of_var, &[int()]),
            Ty::nominal(TypeId(9), vec![int()])
        );
    }

    #[test]
    fn subst_of_an_out_of_range_var_is_unknown() {
        // a payload var with no matching arg fails soft to Unknown.
        assert_eq!(subst(&Ty::Var(TypeVarId(3)), &[int()]), Ty::Unknown);
    }

    #[test]
    fn subst_leaves_a_concrete_payload_untouched() {
        assert_eq!(
            subst(&int(), &[Ty::nominal(ck_hir::TypeId(90), vec![])]),
            int()
        );
    }

    #[test]
    fn carries_payload_answers_true_only_for_a_cached_variant() {
        // The constructor-typing gate: `Maybe::Some` (cached payload) is a
        // constructor; `Maybe::None` (no cache entry) stays a bare value.
        let mut table = PayloadTypeTable::new();
        table.positional.insert(TypeId(1), vec![int()]);
        assert!(table.carries_payload(TypeId(1)));
        assert!(!table.carries_payload(TypeId(2)));
    }

    #[test]
    fn instantiate_misses_an_uncached_variant() {
        let table = PayloadTypeTable::new();
        assert_eq!(table.instantiate(TypeId(1), &[int()]), None);
    }

    #[test]
    fn instantiate_substitutes_each_cached_payload() {
        let mut table = PayloadTypeTable::new();
        table
            .positional
            .insert(TypeId(1), vec![Ty::Var(TypeVarId(0))]);
        assert_eq!(table.instantiate(TypeId(1), &[int()]), Some(vec![int()]));
    }
}
