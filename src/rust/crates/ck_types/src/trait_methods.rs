//! The project-global trait-method table — `TY5`'s front-loaded pass.
//!
//! Sibling to [`crate::build_coherence_table`] and [`crate::build_field_types`]:
//! a project-global, loader-agnostic, sequential pass run **before any body is
//! walked**. It collects every `trait`'s body method signatures into a
//! `TraitId → [TraitMethodSig]` map. Method-call sugar ([`crate::method_call`])
//! reads it to answer "does trait `Tr` declare a method named `m` with this
//! arity?" — the candidate filter that turns `r.f(…)` into `Tr::f(r, …)`.
//!
//! A trait method's receiver is its **first explicit parameter** — CkLang has
//! no privileged `self` ([docs/traits.md](../../../../docs/traits.md), the
//! "every parameter is explicit" rule), so a call `r.f(args…)` matches a method
//! whose parameter list has `args.len() + 1` entries (the receiver plus the
//! call's explicit arguments).
//!
//! **v0 scope.** Parameter and return types are lifted with an **empty**
//! generic-binder map: a method type that names the trait's own type parameter
//! (`fn show(t: T) -> T`) lifts that position to [`Ty::Unknown`] rather than a
//! `Var`. The candidate filter only consults the parameter **count**, and the
//! gating fixtures return concrete types (`String`), so this is exact for them;
//! return-type-parameter substitution (`-> T` → the receiver type) is deferred
//! with the rest of the generic-method machinery (see the `TY5` "deferred"
//! note).

use std::collections::HashMap;

use ck_hir::{Interner, ItemRef, Symbol, TraitId};
use ck_resolve::ProjectModuleTable;
use ck_span::Span;
use ck_syntax::{DeclHead, NameToken, child_nodes};

use crate::Ty;
use crate::lift::lift_type_ref;
use crate::signature::ParsedModule;

/// One trait method's lifted signature: its name (and the name's source span,
/// for `E0728` / `E0729`), its parameter types in order, and its return type.
/// The **receiver** is `params[0]` — the first explicit parameter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TraitMethodSig {
    /// The method's interned name (`show` in `fn show(t: T) -> String`).
    pub name: Symbol,
    /// The source span of the method-name identifier — unused by the resolver
    /// (it underlines the *call*'s method name), kept for parity with the
    /// other declaration tables and any future "declared here" secondary label.
    pub name_span: Span,
    /// The method's parameter types, in source order. Its length is the arity
    /// the call's `args.len() + 1` must equal.
    pub params: Vec<Ty>,
    /// The method's declared return type (`Unit` if it omits `-> Ret`).
    pub ret: Ty,
}

/// The project-global trait-method cache: the method-signature list of every
/// `trait` in the build closure. Read-only after [`build_trait_methods`]
/// returns; the method-call resolver only ever looks up.
#[derive(Default, Debug)]
pub struct TraitMethodTable {
    methods: HashMap<TraitId, Vec<TraitMethodSig>>,
}

impl TraitMethodTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The method signatures declared by `trait_id`, in source order. Empty for
    /// a field-only trait or a trait this pass never saw.
    #[must_use]
    pub fn methods_of(&self, trait_id: TraitId) -> &[TraitMethodSig] {
        self.methods.get(&trait_id).map_or(&[], Vec::as_slice)
    }

    /// The method `trait_id` declares named `name` with exactly `arity`
    /// parameters, if one exists. `arity` is the call's `args.len() + 1` (the
    /// receiver occupies the first parameter slot).
    #[must_use]
    pub fn lookup(&self, trait_id: TraitId, name: Symbol, arity: usize) -> Option<&TraitMethodSig> {
        self.methods_of(trait_id)
            .iter()
            .find(|m| m.name == name && m.params.len() == arity)
    }

    /// Number of traits with at least one method registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.methods.len()
    }

    /// Whether the table holds no traits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.methods.is_empty()
    }
}

/// Walk every page's top-level `trait` declarations and collect each one's
/// method signatures into a [`TraitMethodTable`]. Mirrors
/// [`crate::build_coherence_table`]: one pass over all pages, resolving each
/// trait's name against its own module scope. A trait that resolves to no
/// `TraitId` (fail-soft, the resolver already diagnosed it) contributes nothing.
#[must_use]
pub fn build_trait_methods<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> TraitMethodTable {
    let mut table = TraitMethodTable::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            if let Some(DeclHead::Trait(trait_decl)) = DeclHead::from_node(node) {
                let Some(name_tok) = trait_decl.name() else {
                    continue;
                };
                let Some(trait_id) = lookup_trait(name_tok, page.src, scope, interner) else {
                    continue;
                };
                let sigs: Vec<TraitMethodSig> = trait_decl
                    .methods()
                    .filter_map(|m| lift_method(m, page.src, scope, interner))
                    .collect();
                // A field-only trait yields an empty list; record it anyway so a
                // later lookup short-circuits without re-deciding "seen or not".
                table.methods.entry(trait_id).or_default().extend(sigs);
            }
        }
    }
    table
}

/// Lift one trait-method `FnDecl` (a `TraitMethod` node projected as a
/// [`ck_syntax::FnDecl`]) into a [`TraitMethodSig`]. The parameter and return
/// types lift with an empty generic-binder map (see the module note). A method
/// missing its name token is skipped — the parser already recovered it.
fn lift_method(
    method: ck_syntax::FnDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> Option<TraitMethodSig> {
    let name_tok = method.name()?;
    let name = interner.intern(name_tok.text(src));
    let params: Vec<Ty> = method
        .params()
        .map(|p| lift_type_ref(p.ty(), src, scope, interner, &[]))
        .collect();
    let ret = lift_type_ref(method.return_type(), src, scope, interner, &[]);
    Some(TraitMethodSig {
        name,
        name_span: name_tok.span,
        params,
        ret,
    })
}

/// Resolve a trait-name token to its [`TraitId`] via module scope. `None` for a
/// name that resolves to a non-trait or to nothing (fail-soft).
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

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::TraitData;
    use ck_span::{BytePos, FileId};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    #[test]
    fn lookup_matches_on_name_and_arity_only() {
        let mut interner = Interner::new();
        let show_name = interner.intern("Show");
        let show = interner.alloc_trait(TraitData {
            name: show_name,
            span: span(),
        });
        let show_method = interner.intern("show");
        let mut table = TraitMethodTable::new();
        // `Show` declares one method `show(t: T) -> String`: arity 1, ret String.
        table.methods.insert(
            show,
            vec![TraitMethodSig {
                name: show_method,
                name_span: span(),
                params: vec![Ty::Unknown],
                ret: Ty::String,
            }],
        );

        // Right name, right arity → found, with the recorded return type.
        let hit = table.lookup(show, show_method, 1).expect("method present");
        assert_eq!(hit.ret, Ty::String);
        // Right name, wrong arity (the receiver-only `show` takes 1 parameter,
        // so a call with one explicit arg would need arity 2) → no match.
        assert!(table.lookup(show, show_method, 2).is_none());
        // Unknown method name → no match.
        let beep = interner.intern("beep");
        assert!(table.lookup(show, beep, 1).is_none());
    }
}
