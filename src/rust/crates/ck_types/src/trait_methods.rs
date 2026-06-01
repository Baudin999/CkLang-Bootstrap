//! The project-global trait-method table — `TY5`'s front-loaded pass.
//!
//! Sibling to [`crate::build_coherence_table`] and [`crate::build_field_types`]:
//! a project-global, loader-agnostic, sequential pass run **before any body is
//! walked**. It collects every `trait`'s body method signatures into a
//! `TraitId → [TraitMethodSig]` map. Method-call sugar ([`crate::method_call`])
//! reads it to answer "does trait `Tr` declare a method named `m` with this
//! arity?" — the candidate filter that turns `r.f(…)` into `Tr::f(r, …)`.
//!
//! A trait method's receiver is its **final explicit parameter** (data-last;
//! [inherent-impls-and-receiver-binding](../../../../docs/impl/type-system/inherent-impls-and-receiver-binding.md))
//! — CkLang has no privileged `self` ([docs/traits.md](../../../../docs/traits.md),
//! the "every parameter is explicit" rule), so a call `r.f(args…)` desugars to
//! `Tr::f(args…, r)` and matches a method whose parameter list has
//! `args.len() + 1` entries (the call's explicit arguments, then the receiver).
//!
//! **The trailing-`T` rule (E0730).** The receiver binds the final parameter,
//! whose type must be the bare primary var `T`. A method that *has* a `T`-typed
//! parameter but not in final position (`fn wrong(t: T, s: String)`) clearly
//! means to be method-callable yet put the receiver in the wrong slot — a
//! declaration-time **E0730** ([`e0730`](crate::diag::e0730)). A method with no
//! `T` parameter is simply not `.`-callable, not an error.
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

use ck_diag::Diagnostic;
use ck_hir::{Interner, ItemRef, Symbol, TraitId};
use ck_resolve::ProjectModuleTable;
use ck_span::Span;
use ck_syntax::{DeclHead, NameToken, TypeParam, child_nodes};

use crate::diag::e0730;
use crate::lift::{GenericParam, lift_type_ref};
use crate::signature::ParsedModule;
use crate::{Ty, TypeVarId};

/// One trait method's lifted signature: its name (and the name's source span,
/// for `E0728` / `E0729`), its parameter types in order, and its return type.
/// The **receiver** is `params.last()` — the final explicit parameter (data-last).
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
    /// Under data-last binding the **last** entry is the receiver slot and the
    /// leading entries are the call's explicit arguments.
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
    /// The source span of the **receiver** parameter (the *last* parameter
    /// under data-last binding) — the secondary "parameter declared here" label
    /// on the **E0702** a method call whose receiver is not assignable to that
    /// parameter fires. Falls back to the method-name span for a param-less
    /// method (which never matches a `r.f(…)` call, so the fallback is never the
    /// label of a real diagnostic).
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
    /// receiver occupies the final parameter slot, data-last).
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
///
/// Returns the table plus the declaration-time **E0730** diagnostics — a method
/// whose primary-`T` receiver parameter is not in final position — collected as
/// each method is lifted (the trailing-`T` rule;
/// [inherent-impls-and-receiver-binding · §1](../../../../docs/impl/type-system/inherent-impls-and-receiver-binding.md#1-receiver-binding-is-data-last)).
#[must_use]
pub fn build_trait_methods<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> (TraitMethodTable, Vec<Diagnostic>) {
    let mut table = TraitMethodTable::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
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
                    .filter_map(|m| {
                        lift_method(
                            m,
                            page.src,
                            scope,
                            interner,
                            generics,
                            primary_var,
                            &mut diagnostics,
                        )
                    })
                    .collect();
                // A field-only trait yields an empty list; record it anyway so a
                // later lookup short-circuits without re-deciding "seen or not".
                table.methods.entry(trait_id).or_default().extend(sigs);
            }
        }
    }
    (table, diagnostics)
}

/// Lift one trait-method `FnDecl` (a `TraitMethod` node projected as a
/// [`ck_syntax::FnDecl`]) into a [`TraitMethodSig`]. Parameter and return types
/// lift against `generics` — the one-entry map binding the trait's primary type
/// parameter — so a `-> T` (or a `t: T` receiver) lifts to its [`Ty::Var`]; any
/// other type-parameter name falls through to `Unknown` (see the module note).
/// A method missing its name token is skipped — the parser already recovered it.
///
/// Under data-last binding the receiver is the **last** parameter, so its span
/// (for the E0702 secondary) is `params.last()`'s. The declaration-time
/// **E0730** check (trailing-`T` rule) fires here: a bare-`T` parameter that is
/// not in final position pushes a diagnostic onto `diagnostics`.
fn lift_method(
    method: ck_syntax::FnDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
    generics: &[GenericParam],
    primary_var: Option<TypeVarId>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<TraitMethodSig> {
    let name_tok = method.name()?;
    let name = interner.intern(name_tok.text(src));
    // Collect parameter types and capture each parameter's name + span in one
    // pass; the receiver slot (and its E0702 secondary label) is the *last*
    // parameter under data-last binding.
    let mut params: Vec<Ty> = Vec::new();
    let mut param_idents: Vec<ParamIdent> = Vec::new();
    for p in method.params() {
        let (text, span) = p
            .name()
            .map_or((String::new(), name_tok.span), |n| (n.text(src).to_owned(), n.span));
        param_idents.push(ParamIdent { text, span });
        params.push(lift_type_ref(p.ty(), src, scope, interner, generics));
    }
    let recv_param_span = param_idents.last().map_or(name_tok.span, |p| p.span);
    if let Some(diag) = check_receiver_position(&params, &param_idents, primary_var) {
        diagnostics.push(diag);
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

/// One parameter's source identifier and span, captured during the lift so the
/// E0730 check can name and underline a mis-placed receiver parameter.
struct ParamIdent {
    text: String,
    span: Span,
}

/// The declaration-time trailing-`T` check (**E0730**). The receiver binds the
/// final parameter, whose type must be the bare primary var `T`. If a parameter
/// *is* the bare `T` (so the method clearly means to be method-callable) but the
/// **final** parameter is not, the receiver `T` is misplaced — fire E0730 on the
/// first such mis-placed parameter. A method with no bare-`T` parameter at all
/// is a legal non-method (no receiver to misplace), so it is not an error; nor
/// is a trailing `List<T>` — only the *bare* `T` counts as the receiver slot.
fn check_receiver_position(
    params: &[Ty],
    param_idents: &[ParamIdent],
    primary_var: Option<TypeVarId>,
) -> Option<Diagnostic> {
    let primary = primary_var?;
    let is_bare_t = |t: &Ty| matches!(t, Ty::Var(v) if *v == primary);
    // No receiver to misplace if the method names no bare `T`, or if the final
    // parameter already *is* the bare `T` (the well-formed data-last shape).
    if params.last().is_some_and(&is_bare_t) || !params.iter().any(&is_bare_t) {
        return None;
    }
    // Some bare `T` exists but the final parameter is not it: fire on the first
    // mis-placed `T` parameter.
    let idx = params.iter().position(&is_bare_t)?;
    let ident = &param_idents[idx];
    Some(e0730(&ident.text, ident.span))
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
        let MethodResolution::Resolved { trait_id, ret, .. } = resolution else {
            panic!("expected a resolved method");
        };
        assert_eq!(trait_id, clone);
        assert_eq!(ret, Ty::Var(receiver));
    }

    #[test]
    fn receiver_not_assignable_to_final_parameter_is_a_mismatch() {
        use crate::coherence::ProjectCoherenceTable;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::predicate::{Predicate, PredicateBound};

        let mut interner = Interner::new();
        let countable_name = interner.intern("Countable");
        let countable = interner.alloc_trait(TraitData {
            name: countable_name,
            span: span(),
        });
        let count = interner.intern("count");

        // `trait Countable<T> { fn count(label: String, n: Int) -> Int }`: under
        // data-last the receiver binds the *final* parameter (`n: Int`), a
        // concrete `Int` — not the primary type var.
        let primary = TypeVarId(3);
        let mut table = TraitMethodTable::new();
        table.methods.insert(
            countable,
            vec![TraitMethodSig {
                name: count,
                name_span: span(),
                params: vec![Ty::String, Ty::Primitive(crate::Primitive::Int)],
                ret: Ty::Primitive(crate::Primitive::Int),
                primary_var: Some(primary),
                recv_param_span: span(),
            }],
        );

        // A receiver `Ty::Var(99)` bound by `where R is Countable`, called with
        // one explicit arg (arity 2). Name + arity match, but `R` is not
        // assignable to the *final* `Int` receiver slot → E0702.
        let receiver = TypeVarId(99);
        let predicates = vec![Predicate {
            var: receiver,
            constrained_name: interner.intern("R"),
            bound: PredicateBound::Trait(countable),
            span: span(),
        }];
        let resolution = resolve_method_call(
            &Ty::Var(receiver),
            count,
            2,
            &ProjectCoherenceTable::new(),
            &table,
            &predicates,
        );

        // The receiver is checked against the *last* parameter (`Int`), not the
        // first (`String`) — proof the data-last slot moved.
        let MethodResolution::ReceiverMismatch { expected, .. } = resolution else {
            panic!("expected a receiver mismatch, got a different resolution");
        };
        assert_eq!(expected, Ty::Primitive(crate::Primitive::Int));
    }

    #[test]
    fn resolved_call_surfaces_the_substituted_leading_parameters() {
        use crate::coherence::ProjectCoherenceTable;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::predicate::{Predicate, PredicateBound};

        let mut interner = Interner::new();
        let pair_name = interner.intern("Pair");
        let pair = interner.alloc_trait(TraitData {
            name: pair_name,
            span: span(),
        });
        let join = interner.intern("join");

        // `trait Pair<T> { fn join(s: String, t: T) -> T }`: the leading param is
        // a concrete `String`, the final param is the bare-`T` receiver slot.
        let primary = TypeVarId(5);
        let mut table = TraitMethodTable::new();
        table.methods.insert(
            pair,
            vec![TraitMethodSig {
                name: join,
                name_span: span(),
                params: vec![Ty::String, Ty::Var(primary)],
                ret: Ty::Var(primary),
                primary_var: Some(primary),
                recv_param_span: span(),
            }],
        );

        let receiver = TypeVarId(99);
        let predicates = vec![Predicate {
            var: receiver,
            constrained_name: interner.intern("R"),
            bound: PredicateBound::Trait(pair),
            span: span(),
        }];
        // `r.join("x")` on a `Var(99)` receiver: arity 2 (one explicit arg + the
        // receiver). The receiver binds the final bare-`T` slot, so it resolves;
        // the surfaced parameter list must carry the leading `String` to check
        // the explicit argument against, plus the substituted receiver slot.
        let resolution = resolve_method_call(
            &Ty::Var(receiver),
            join,
            2,
            &ProjectCoherenceTable::new(),
            &table,
            &predicates,
        );

        let MethodResolution::Resolved { params, ret, .. } = resolution else {
            panic!("expected a resolved method");
        };
        assert_eq!(params, vec![Ty::String, Ty::Var(receiver)]);
        assert_eq!(ret, Ty::Var(receiver));
    }

    #[test]
    fn misplaced_primary_receiver_parameter_is_e0730() {
        // `fn wrong(t: T, s: String)`: a bare-`T` parameter exists but is not in
        // final position (the final is `String`), so the receiver `T` is
        // misplaced → E0730.
        let primary = TypeVarId(1);
        let params = vec![Ty::Var(primary), Ty::String];
        let idents = vec![
            ParamIdent {
                text: "t".to_owned(),
                span: span(),
            },
            ParamIdent {
                text: "s".to_owned(),
                span: span(),
            },
        ];
        let diag = check_receiver_position(&params, &idents, Some(primary))
            .expect("a misplaced primary-`T` receiver fires E0730");
        assert_eq!(diag.code, "E0730");
    }

    #[test]
    fn trailing_primary_and_no_primary_are_not_e0730() {
        let primary = TypeVarId(1);
        let idents = |n: usize| -> Vec<ParamIdent> {
            (0..n)
                .map(|_| ParamIdent {
                    text: "p".to_owned(),
                    span: span(),
                })
                .collect()
        };

        // `fn one(t: T)` — final param is the bare `T`: legal, no E0730.
        assert!(
            check_receiver_position(&[Ty::Var(primary)], &idents(1), Some(primary)).is_none()
        );
        // `fn four(t: T, s: String, v: T)` — final param is bare `T`, so the
        // leading `t: T` is a free argument, not a misplaced receiver: legal.
        let four = vec![Ty::Var(primary), Ty::String, Ty::Var(primary)];
        assert!(check_receiver_position(&four, &idents(3), Some(primary)).is_none());
        // `fn two()` / `fn plain(s: String)` — no bare `T` at all: a legal
        // non-method, never E0730.
        assert!(check_receiver_position(&[], &idents(0), Some(primary)).is_none());
        assert!(check_receiver_position(&[Ty::String], &idents(1), Some(primary)).is_none());
        // A trailing `Unknown` (how a non-primary type-param lifts) is *not* the
        // bare primary `T`, so a leading bare `T` with a non-`T` tail still fires.
        let tail_unknown = vec![Ty::Var(primary), Ty::Unknown];
        assert!(check_receiver_position(&tail_unknown, &idents(2), Some(primary)).is_some());
    }
}
