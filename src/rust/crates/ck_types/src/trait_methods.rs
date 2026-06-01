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
//! **Primary-type-parameter binding.** Parameter and return types lift against
//! a one-entry generic-binder map for the trait's **primary** type parameter
//! (the `T` in `trait Show<T>`): a method type naming it (`fn duplicate(t: T)
//! -> T`) lifts that position to a [`Ty::Var`], and the resolver substitutes the
//! receiver's type for it at the call site — so `c.duplicate()` on a `Cat` types
//! `Cat`, not `Unknown`. Only the first type parameter is bound, because the
//! coherence table keys on the implementing type (the first type argument), so
//! that is the parameter the receiver pins; a method naming a *second* type
//! parameter lifts it to [`Ty::Unknown`] (sound fail-soft). The candidate filter
//! itself still consults only the parameter **count**.

use std::collections::HashMap;

use ck_hir::{Interner, ItemRef, Symbol, TraitId};
use ck_resolve::ProjectModuleTable;
use ck_span::Span;
use ck_syntax::{DeclHead, NameToken, TypeParam, child_nodes};

use crate::lift::{GenericParam, lift_type_ref};
use crate::signature::ParsedModule;
use crate::{Ty, TypeVarId};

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
    /// the call's `args.len() + 1` must equal. A position naming the trait's
    /// primary type parameter is a [`Ty::Var`]\([`primary_var`](Self::primary_var)).
    pub params: Vec<Ty>,
    /// The method's declared return type (`Unit` if it omits `-> Ret`). A `-> T`
    /// naming the trait's primary type parameter lifts to a [`Ty::Var`]; the
    /// resolver substitutes the receiver's type for it at the call site (`TY5`'s
    /// return-type-parameter binding), so `c.duplicate()` on a `Cat` types `Cat`.
    pub ret: Ty,
    /// The trait's primary type parameter (the `T` in `trait Show<T>`), as the
    /// [`Ty::Var`] [`params`](Self::params) / [`ret`](Self::ret) lift it to —
    /// `None` for a trait with no type parameter (a field-only or `<>` trait).
    /// The method-call resolver substitutes the receiver's type for this var.
    pub primary_var: Option<TypeVarId>,
    /// The source span of the **receiver** parameter (`params[0]`) — the
    /// secondary "parameter declared here" label on the **E0702** a method call
    /// whose receiver is not assignable to that parameter fires. Falls back to
    /// the method-name span for a param-less method (which never matches a
    /// `r.f(…)` call, so the fallback is never the label of a real diagnostic).
    pub recv_param_span: Span,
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
    // A monotonic counter for the type-variable ids the trait's primary type
    // parameter lifts to. The ids are local to this table — a method sig's
    // `Ty::Var` only appears in its own trait's signatures and is substituted
    // away by the resolver before it reaches the body type-world — so they
    // never need to agree with the per-fn vars the signature pass allocates.
    let mut next_var = 0u32;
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
                // Bind the trait's primary type parameter (`T` in `Show<T>`) to
                // a fresh var so a method's `-> T` lifts to `Ty::Var` rather
                // than `Unknown`; the resolver substitutes the receiver type.
                let primary = primary_type_param(trait_decl, page.src, interner, &mut next_var);
                let generics: &[GenericParam] = primary.as_slice();
                let primary_var = primary.first().map(|p| p.var);
                let sigs: Vec<TraitMethodSig> = trait_decl
                    .methods()
                    .filter_map(|m| lift_method(m, page.src, scope, interner, generics, primary_var))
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
/// [`ck_syntax::FnDecl`]) into a [`TraitMethodSig`]. Parameter and return types
/// lift against `generics` — the one-entry map binding the trait's primary type
/// parameter — so a `-> T` (or a `t: T` receiver) lifts to its [`Ty::Var`]; any
/// other type-parameter name falls through to `Unknown` (see the module note).
/// A method missing its name token is skipped — the parser already recovered it.
fn lift_method(
    method: ck_syntax::FnDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
    generics: &[GenericParam],
    primary_var: Option<TypeVarId>,
) -> Option<TraitMethodSig> {
    let name_tok = method.name()?;
    let name = interner.intern(name_tok.text(src));
    // Collect parameter types and capture the receiver (`params[0]`) span for
    // the E0702 secondary label in one pass.
    let mut params: Vec<Ty> = Vec::new();
    let mut recv_param_span = name_tok.span;
    for (i, p) in method.params().enumerate() {
        if i == 0 {
            recv_param_span = p.name().map_or(name_tok.span, |n| n.span);
        }
        params.push(lift_type_ref(p.ty(), src, scope, interner, generics));
    }
    let ret = lift_type_ref(method.return_type(), src, scope, interner, generics);
    Some(TraitMethodSig {
        name,
        name_span: name_tok.span,
        params,
        ret,
        primary_var,
        recv_param_span,
    })
}

/// The trait's **primary type parameter** as a one-entry [`GenericParam`] map
/// (or empty for a trait with none): the first bare binder of `trait Tr<…>`
/// (`T` in `Show<T>`), skipping value parameters (`size: Size`). A fresh
/// [`TypeVarId`] is drawn from `next_var` so a method's `-> T` lifts to a
/// `Ty::Var` the resolver later binds to the receiver's type. Only the *first*
/// type parameter is bound — the coherence table keys on the implementing type
/// (the first type argument), so that is the one the receiver pins; a method
/// naming a second type parameter stays `Unknown` (sound fail-soft).
fn primary_type_param(
    trait_decl: ck_syntax::TraitDecl<'_>,
    src: &str,
    interner: &mut Interner,
    next_var: &mut u32,
) -> Vec<GenericParam> {
    let Some(param) = trait_decl
        .generic_params()
        .into_iter()
        .find(|p: &TypeParam<'_>| p.annotation().is_none())
    else {
        return Vec::new();
    };
    let tok = param.name();
    let var = TypeVarId(*next_var);
    *next_var += 1;
    vec![GenericParam {
        name: interner.intern(tok.text(src)),
        var,
        decl_span: tok.span,
    }]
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
                primary_var: None,
                recv_param_span: span(),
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

    #[test]
    fn return_type_parameter_binds_to_the_receiver() {
        use crate::coherence::ProjectCoherenceTable;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::predicate::{Predicate, PredicateBound};

        let mut interner = Interner::new();
        let clone_name = interner.intern("Clone");
        let clone = interner.alloc_trait(TraitData {
            name: clone_name,
            span: span(),
        });
        let duplicate = interner.intern("duplicate");

        // `trait Clone<T> { fn duplicate(t: T) -> T }`: the primary type
        // parameter is `Ty::Var(7)`, and the method both takes and returns it.
        let primary = TypeVarId(7);
        let mut table = TraitMethodTable::new();
        table.methods.insert(
            clone,
            vec![TraitMethodSig {
                name: duplicate,
                name_span: span(),
                params: vec![Ty::Var(primary)],
                ret: Ty::Var(primary),
                primary_var: Some(primary),
                recv_param_span: span(),
            }],
        );

        // A receiver `Ty::Var(99)` bound by `where R is Clone` — the symbolic
        // path, so no coherence row is consulted.
        let receiver = TypeVarId(99);
        let predicates = vec![Predicate {
            var: receiver,
            constrained_name: interner.intern("R"),
            bound: PredicateBound::Trait(clone),
            span: span(),
        }];
        let resolution = resolve_method_call(
            &Ty::Var(receiver),
            duplicate,
            1,
            &ProjectCoherenceTable::new(),
            &table,
            &predicates,
        );

        // `-> T` must come back as the *receiver's* type (`Var(99)`), not the
        // trait's internal `Var(7)` and not the fail-soft `Unknown`.
        let MethodResolution::Resolved { trait_id, ret } = resolution else {
            panic!("expected a resolved method");
        };
        assert_eq!(trait_id, clone);
        assert_eq!(ret, Ty::Var(receiver));
    }

    #[test]
    fn receiver_not_assignable_to_first_parameter_is_a_mismatch() {
        use crate::coherence::ProjectCoherenceTable;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::predicate::{Predicate, PredicateBound};

        let mut interner = Interner::new();
        let from_string_name = interner.intern("FromString");
        let from_string = interner.alloc_trait(TraitData {
            name: from_string_name,
            span: span(),
        });
        let parse = interner.intern("parse");

        // `trait FromString<T> { fn parse(s: String) -> T }`: the receiver slot
        // (`params[0]`) is a concrete `String`, *not* the primary parameter.
        let primary = TypeVarId(3);
        let mut table = TraitMethodTable::new();
        table.methods.insert(
            from_string,
            vec![TraitMethodSig {
                name: parse,
                name_span: span(),
                params: vec![Ty::String],
                ret: Ty::Var(primary),
                primary_var: Some(primary),
                recv_param_span: span(),
            }],
        );

        // A receiver `Ty::Var(99)` bound by `where R is FromString` — name and
        // arity match, but `R` is not assignable to the `String` receiver slot.
        let receiver = TypeVarId(99);
        let predicates = vec![Predicate {
            var: receiver,
            constrained_name: interner.intern("R"),
            bound: PredicateBound::Trait(from_string),
            span: span(),
        }];
        let resolution = resolve_method_call(
            &Ty::Var(receiver),
            parse,
            1,
            &ProjectCoherenceTable::new(),
            &table,
            &predicates,
        );

        // Method found, but the receiver is the wrong type for it → E0702, with
        // the expected `String` parameter type carried for the diagnostic.
        let MethodResolution::ReceiverMismatch { expected, .. } = resolution else {
            panic!("expected a receiver mismatch, got a different resolution");
        };
        assert_eq!(expected, Ty::String);
    }
}
