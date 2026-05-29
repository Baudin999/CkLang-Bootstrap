//! The project-global coherence table — `TY4a`'s front-loaded pass.
//!
//! Sibling to [N2's effect-uniqueness](../../../../docs/impl/resolution/N2-effect-uniqueness.md)
//! walk and to TY2's [`lift_signatures`](crate::lift_signatures): a
//! project-global, loader-agnostic, sequential pass that runs **before any
//! per-function check**. It collects every `impl Trait<Type, …>` in the build
//! closure into a `(TraitId, TypeId) → ImplId` map — the
//! [strict-orphan](../../../../docs/traits.md#strict-orphan-rule) coherence
//! key. A second registration for the same `(Trait, Type)` pair is
//! **E0709 duplicate impl**, citing both sites.
//!
//! Per the [TY4 design](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#there-is-no-solver),
//! `T is Trait` is then *one hash probe* in this table — no candidate ranking,
//! no overlap adjudication, no per-crate qualification. `TY4a` builds the table;
//! [`TY4b`](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md)
//! consults it for predicate checking.
//!
//! **Fail-soft resolution.** An impl whose trait reference or implementing-type
//! reference does not resolve to a `Trait` / `Type` in module scope contributes
//! no row (the "unknown trait in impl" diagnostic is a later slice's). The
//! implementing type is the **first** type argument (`impl Show<Point>` →
//! `Point`); a first argument that is a primitive (no `TypeId` yet) or a value
//! argument is skipped — the language-defined primitive coherence rows land
//! with `TY4c` (the auto-derive / `Equals` / `Hash` slice).

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{ImplData, ImplId, Interner, ItemRef, TraitId, TypeId};
use ck_resolve::ProjectModuleTable;
use ck_syntax::{DeclHead, ImplDecl, NameToken, child_nodes};

use crate::diag::e0709;
use crate::signature::ParsedModule;

/// The project-global coherence table: one [`ImplId`] per `(TraitId, TypeId)`
/// pair. Read-only after [`build_coherence_table`] returns; predicate checks
/// only ever look up.
#[derive(Default, Debug)]
pub struct ProjectCoherenceTable {
    rows: HashMap<(TraitId, TypeId), ImplId>,
}

impl ProjectCoherenceTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The impl registered for `(trait_id, ty)`, if any. The `TY4b` predicate
    /// check's `T is Trait` leaf is exactly this lookup.
    #[must_use]
    pub fn impl_of(&self, trait_id: TraitId, ty: TypeId) -> Option<ImplId> {
        self.rows.get(&(trait_id, ty)).copied()
    }

    /// Whether `(trait_id, ty)` has an impl — the Boolean form of
    /// [`Self::impl_of`].
    #[must_use]
    pub fn implements(&self, trait_id: TraitId, ty: TypeId) -> bool {
        self.rows.contains_key(&(trait_id, ty))
    }

    /// Number of registered `(Trait, Type)` rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the table holds no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Walk every page's top-level `impl` declarations and build the
/// project-global coherence table. Mirrors [`crate::lift_signatures`]: one
/// pass over all pages, resolving each impl's trait + implementing-type
/// reference against its own module scope. A duplicate `(Trait, Type)` pair
/// fires **E0709** at the second impl, citing the first.
#[must_use]
pub fn build_coherence_table<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> (ProjectCoherenceTable, Vec<Diagnostic>) {
    let mut table = ProjectCoherenceTable::new();
    let mut diagnostics = Vec::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            if let Some(DeclHead::Impl(impl_decl)) = DeclHead::from_node(node) {
                register_impl(
                    impl_decl,
                    page.src,
                    scope,
                    interner,
                    &mut table,
                    &mut diagnostics,
                );
            }
        }
    }
    (table, diagnostics)
}

/// Resolve one impl's `(Trait, Type)` key and register it, or fire E0709 on a
/// duplicate. Fail-soft: an unresolvable trait or implementing type contributes
/// no row.
fn register_impl(
    impl_decl: ImplDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
    table: &mut ProjectCoherenceTable,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some((trait_id, ty, span)) = resolve_impl_key(impl_decl, src, scope, interner) else {
        return;
    };
    let impl_id = interner.alloc_impl(ImplData { trait_id, ty, span });
    if let Some(&prior) = table.rows.get(&(trait_id, ty)) {
        // Strict-orphan violation: keep the first registration, report the
        // second. The first impl's span is the secondary label.
        let prior_span = interner.impl_data(prior).span;
        let trait_name = interner
            .resolve(interner.trait_data(trait_id).name)
            .to_owned();
        let type_name = interner.resolve(interner.type_data(ty).name).to_owned();
        diagnostics.push(e0709(&trait_name, &type_name, span, prior_span));
    } else {
        table.rows.insert((trait_id, ty), impl_id);
    }
}

/// Resolve an impl's trait reference and implementing-type reference to
/// handles, returning the coherence key plus the span E0709 points at (the
/// trait-reference token of this impl). `None` when either reference fails to
/// resolve to the expected kind (fail-soft — a later slice diagnoses an
/// unknown trait / type in an impl head).
fn resolve_impl_key(
    impl_decl: ImplDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> Option<(TraitId, TypeId, ck_span::Span)> {
    let trait_tok = impl_decl.trait_name()?;
    let type_tok = impl_decl.self_type_name()?;
    let trait_id = lookup_trait(trait_tok, src, scope, interner)?;
    let ty = lookup_type(type_tok, src, scope, interner)?;
    Some((trait_id, ty, trait_tok.span))
}

/// Resolve a trait-name token to its [`TraitId`] via module scope.
fn lookup_trait(
    tok: NameToken,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> Option<TraitId> {
    let sym = interner.intern(tok.text(src));
    match scope.lookup(sym)?.item {
        ItemRef::Trait(id) => Some(id),
        _ => None,
    }
}

/// Resolve an implementing-type token to its [`TypeId`] via module scope.
fn lookup_type(
    tok: NameToken,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> Option<TypeId> {
    let sym = interner.intern(tok.text(src));
    match scope.lookup(sym)?.item {
        ItemRef::Type(id) => Some(id),
        _ => None,
    }
}
