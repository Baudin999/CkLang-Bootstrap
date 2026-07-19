//! `where`-predicate IR and lift — `TY4b`'s signature-side half.
//!
//! A `where`-clause (`fn show_all<T>(xs: List<T>) where T is Show`) is the
//! **manifest** trait bound the AI consumer reads at the signature without
//! descending into the body
//! ([TY4 · there is no solver](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#there-is-no-solver)).
//! This module lifts each predicate of the parser's flat
//! [`WhereClause`](ck_syntax::SyntaxKind::WhereClause) into a [`Predicate`]:
//! the constrained type variable (the `T`) plus a [`PredicateBound`] leaf the
//! [per-call check](crate::check) decides with one lookup.
//!
//! Each leaf is one of three decidable shapes:
//! - **trait** — `T is Show`, resolved to a [`TraitId`]; the check is one probe
//!   of the [`ProjectCoherenceTable`](crate::ProjectCoherenceTable).
//! - **concrete** — `T is Cat`, lifted to a [`Ty`]; the check is one
//!   [`assignable`](crate::assignable) call.
//! - **stub** — `T is Ord`, a trait the stdlib has not landed yet
//!   ([TY4 · Ord and float `==`](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#whats-open));
//!   reaching it fires the **E0712** placeholder until the trait exists.
//!
//! A predicate whose constrained side is not a bare generic parameter, or whose
//! bound resolves to none of the above, is dropped (fail-soft) — the body still
//! types, and the malformed-bound diagnostic is a later slice's. The Boolean
//! combinators (`and` / `or` / `is not`) the spec describes are **not** lifted
//! here: the parser does not yet produce them in a `where`-clause (it reads a
//! comma-separated list of `T is Bound` atoms, which is the conjunction), so
//! `TY4b` checks the atom conjunction the parser emits and the combinators wait on
//! the parser extension (`docs/impl/type-system/TY4-constraints-and-coherence.md#whats-open`).

use ck_hir::{Interner, ItemRef, ModuleScope, Symbol, TraitId};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef, WherePredicate};

use crate::lift::{GenericParamMap, lift_required_type_ref};
use crate::{Ty, TypeVarId};

/// The interned spelling a `where T is Ord` bound must match to fire the
/// **E0712** stub. The single spot the stub is keyed off; the stdlib pass that
/// lands the comparison trait removes this constant and the [`PredicateBound::Stub`]
/// arm together (the `E0402` retirement precedent — see
/// [TY4 · what's open](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#whats-open)).
const STUB_TRAIT_NAME: &str = "Ord";

/// One lifted `where`-clause predicate: the constrained generic-parameter
/// variable, the bound it must satisfy, and the source span of the bound (the
/// E0710 / E0712 secondary-label target). The constrained binder's display name
/// is carried so the per-call check can render `T is Show` without re-reading
/// the signature.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Predicate {
    /// The constrained type variable — the `T` in `T is Show`, resolved to the
    /// fn's own canonical [`TypeVarId`] at lift time.
    pub var: TypeVarId,
    /// The constrained binder's interned name (`T`), for diagnostic rendering.
    pub constrained_name: Symbol,
    /// The bound the constrained type must satisfy.
    pub bound: PredicateBound,
    /// The bound type-expression's source span.
    pub span: Span,
}

/// A `where`-predicate's bound leaf — one decidable lookup each.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PredicateBound {
    /// `T is Show` — decided by a [`ProjectCoherenceTable`](crate::ProjectCoherenceTable)
    /// probe for `(Trait, ConcreteType)`.
    Trait(TraitId),
    /// `T is Cat` — decided by [`assignable`](crate::assignable) of the concrete
    /// `T` against this type.
    Concrete(Ty),
    /// `T is Ord` (or any not-yet-landed trait spelled like the
    /// [`STUB_TRAIT_NAME`]) — reaching it fires the **E0712** stub. Carries the
    /// bound's interned name so the diagnostic names the missing trait.
    Stub(Symbol),
    /// `T is i8 or i16 or … or u64` — a **union bound**: the constrained type
    /// must be one of the enumerated members (the Floor scalar-ISA leaves'
    /// `where`-lists are all this shape). Decided by [`assignable`](crate::assignable)
    /// of the concrete `T` against each member; membership in *any* satisfies
    /// the bound, a member of *none* is the unsatisfied-bound **E0750**. Carries
    /// the members in source order (for the diagnostic's `A or B` rendering).
    Union(Vec<Ty>),
}

/// Lift a fn's `where`-clause predicates into [`Predicate`]s, resolving each
/// bound against the module scope. The `generics` map is the fn's own
/// generic-parameter binders (so the constrained side resolves to a
/// [`Ty::Var`]); a predicate whose constrained side is not a bare binder, or
/// whose bound resolves to none of the [`PredicateBound`] leaves, is dropped
/// fail-soft.
#[must_use]
pub fn lift_where_predicates(
    fn_decl: ck_syntax::FnDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Vec<Predicate> {
    let mut out = Vec::new();
    for predicate in fn_decl.where_predicates() {
        if let Some(lifted) = lift_one(predicate, src, scope, interner, generics) {
            out.push(lifted);
        }
    }
    out
}

/// Lift one `Constrained is Bound` predicate, or `None` when either side does
/// not resolve to a shape `TY4b` checks.
fn lift_one(
    predicate: WherePredicate<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Option<Predicate> {
    // The constrained side must be a bare generic-parameter binder — `T`, not a
    // concrete type or a composite. Lift it; only a `Ty::Var` is a predicate
    // TY4b can carry through to the call-site check.
    let Ty::Var(var) =
        lift_required_type_ref(predicate.constrained, src, scope, interner, generics)
    else {
        return None;
    };
    let constrained_name = generics
        .iter()
        .find(|p| p.var == var)
        .map_or_else(|| interner.intern(""), |p| p.name);
    let span = predicate.bound.node().span;
    let bound = resolve_bound(predicate.bound, src, scope, interner, generics)?;
    Some(Predicate {
        var,
        constrained_name,
        bound,
        span,
    })
}

/// Resolve a bound type-expression to a [`PredicateBound`]. A single-segment
/// head that names a trait is [`PredicateBound::Trait`]; a head that lifts to a
/// concrete [`Ty`] is [`PredicateBound::Concrete`]; the not-yet-landed
/// comparison trait is [`PredicateBound::Stub`]. Everything else is `None`
/// (dropped fail-soft).
fn resolve_bound(
    bound: TypeRef<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Option<PredicateBound> {
    // A union bound (`T is i8 or … or u64`) is an *enumerated* set of concrete
    // member types — the Floor scalar-ISA `where`-lists. Lift each member to its
    // concrete `Ty`; the call-site check decides membership by `assignable`
    // against the list. Fail-soft if fewer than two members survive or any
    // member does not lift to a concrete type (a not-yet-supported trait union),
    // matching the drop discipline the single-leaf paths use below.
    if bound.is_union() {
        let members: Vec<Ty> = bound
            .members()
            .map(|member| lift_required_type_ref(member, src, scope, interner, generics))
            .collect();
        if members.len() < 2 || members.iter().any(|ty| matches!(ty, Ty::Unknown)) {
            return None;
        }
        return Some(PredicateBound::Union(members));
    }
    let head = head_segment_name(bound.node(), src)?;

    // A trait reference is the coherence-probe leaf. Resolve it before the
    // concrete lift, because a trait name has no `Ty` (a trait is not a type)
    // and would otherwise fall through to `Unknown`.
    let head_sym = interner.intern(head);
    if let Some(entry) = scope.lookup(head_sym)
        && let ItemRef::Trait(trait_id) = entry.item
    {
        return Some(PredicateBound::Trait(trait_id));
    }

    // Not a trait: try the concrete lift. A primitive or a nominal type is an
    // `assignable` leaf.
    let ty = lift_required_type_ref(bound, src, scope, interner, generics);
    if !matches!(ty, Ty::Unknown) {
        return Some(PredicateBound::Concrete(ty));
    }

    // The bound resolved to nothing. The one carve-out is the comparison trait
    // the stdlib has not landed: reaching `T is Ord` is the E0712 stub.
    if head == STUB_TRAIT_NAME {
        return Some(PredicateBound::Stub(head_sym));
    }
    None
}

/// The head identifier of a single-segment `TypeExpr`'s `TypePath`, or `None`
/// for a multi-segment path (`Mod::Trait`) — qualified bound resolution is a
/// later slice, mirroring the type lift's single-segment restriction.
fn head_segment_name<'a>(type_expr: &'a SyntaxNode, src: &'a str) -> Option<&'a str> {
    let path = first_child_of_kind(type_expr, SyntaxKind::TypePath)?;
    let mut idents = path.children.iter().filter_map(|child| match child {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
            Some(&src[t.span.start.to_usize()..t.span.end.to_usize()])
        }
        _ => None,
    });
    let head = idents.next()?;
    // A second segment means a qualified path — not a TY4b leaf.
    if idents.next().is_some() {
        return None;
    }
    Some(head)
}

/// The first direct child node of `node` of kind `kind`.
fn first_child_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == kind => Some(n.as_ref()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lift::GenericParam;
    use ck_hir::{ModuleData, SymbolEntry, TraitData, TypeData, Visibility};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::{BytePos, FileId};
    use ck_syntax::{DeclHead, child_nodes};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    fn entry(name: Symbol, item: ItemRef) -> SymbolEntry {
        SymbolEntry {
            name,
            name_span: span(),
            item,
            vis: Visibility::Public,
            has_header: true,
            has_impl: true,
        }
    }

    /// A scope holding a `trait Show` and a `record Cat`, the two
    /// kinds a `where`-bound resolves against.
    fn scope_with(interner: &mut Interner) -> ModuleScope {
        let m = interner.intern("M");
        let module = interner.alloc_module(ModuleData {
            name: m,
            span: span(),
        });
        let show = interner.intern("Show");
        let show_id = interner.alloc_trait(TraitData {
            name: show,
            span: span(),
        });
        let cat = interner.intern("Cat");
        let cat_id = interner.alloc_type(TypeData {
            name: cat,
            span: span(),
        });
        let dog = interner.intern("Dog");
        let dog_id = interner.alloc_type(TypeData {
            name: dog,
            span: span(),
        });
        let mut scope = ModuleScope::new(module);
        scope.insert(entry(show, ItemRef::Trait(show_id))).unwrap();
        scope.insert(entry(cat, ItemRef::Type(cat_id))).unwrap();
        scope.insert(entry(dog, ItemRef::Type(dog_id))).unwrap();
        scope
    }

    /// Parse `src`, lift the first `fn`'s `where`-predicates against a single
    /// generic binder `T` (var 0). Returns the lifted predicates.
    fn lift_first_fn(src: &str, scope: &ModuleScope, interner: &mut Interner) -> Vec<Predicate> {
        let out = parse(FileId(0), lex(FileId(0), src));
        assert!(out.diagnostics.is_empty(), "parse: {:?}", out.diagnostics);
        let fn_node = child_nodes(&out.tree)
            .find(|n| matches!(DeclHead::from_node(n), Some(DeclHead::Fn(_))))
            .expect("a fn decl");
        let Some(DeclHead::Fn(fn_decl)) = DeclHead::from_node(fn_node) else {
            unreachable!()
        };
        let t = interner.intern("T");
        let binders = vec![GenericParam {
            name: t,
            var: TypeVarId(0),
            decl_span: span(),
        }];
        lift_where_predicates(fn_decl, src, scope, interner, &binders)
    }

    #[test]
    fn trait_bound_resolves_to_trait_leaf() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        let preds = lift_first_fn(
            "mod M\nfn f<T>(x: T) -> T where T is Show { x }\n",
            &scope,
            &mut interner,
        );
        assert_eq!(preds.len(), 1);
        assert_eq!(preds[0].var, TypeVarId(0));
        assert!(matches!(preds[0].bound, PredicateBound::Trait(_)));
    }

    #[test]
    fn concrete_bound_resolves_to_concrete_leaf() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        let preds = lift_first_fn(
            "mod M\nfn f<T>(x: T) -> T where T is Cat { x }\n",
            &scope,
            &mut interner,
        );
        assert_eq!(preds.len(), 1);
        assert!(matches!(
            preds[0].bound,
            PredicateBound::Concrete(Ty::Nominal { .. })
        ));
    }

    #[test]
    fn ord_bound_resolves_to_stub() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        let preds = lift_first_fn(
            "mod M\nfn f<T>(x: T) -> T where T is Ord { x }\n",
            &scope,
            &mut interner,
        );
        assert_eq!(preds.len(), 1);
        assert!(matches!(preds[0].bound, PredicateBound::Stub(_)));
    }

    #[test]
    fn union_bound_lifts_to_union_leaf() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        let preds = lift_first_fn(
            "mod M\nfn f<T>(x: T) -> T where T is Cat or Dog { x }\n",
            &scope,
            &mut interner,
        );
        assert_eq!(preds.len(), 1);
        let PredicateBound::Union(members) = &preds[0].bound else {
            panic!("expected a union bound, got {:?}", preds[0].bound);
        };
        assert_eq!(members.len(), 2);
        assert!(members.iter().all(|m| matches!(m, Ty::Nominal { .. })));
    }

    #[test]
    fn union_bound_with_an_unknown_member_is_dropped() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        // `Nope` is neither trait nor concrete type — a union carrying it lifts
        // no member and is dropped fail-soft (the single-leaf drop discipline).
        let preds = lift_first_fn(
            "mod M\nfn f<T>(x: T) -> T where T is Cat or Nope { x }\n",
            &scope,
            &mut interner,
        );
        assert!(preds.is_empty());
    }

    #[test]
    fn unknown_bound_is_dropped() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        // `Nope` is neither a trait, a concrete type, nor the comparison stub.
        let preds = lift_first_fn(
            "mod M\nfn f<T>(x: T) -> T where T is Nope { x }\n",
            &scope,
            &mut interner,
        );
        assert!(preds.is_empty());
    }

    #[test]
    fn two_predicates_lift_as_conjunction() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        let preds = lift_first_fn(
            "mod M\nfn f<T>(x: T) -> T where T is Show, T is Cat { x }\n",
            &scope,
            &mut interner,
        );
        assert_eq!(preds.len(), 2);
        assert!(matches!(preds[0].bound, PredicateBound::Trait(_)));
        assert!(matches!(preds[1].bound, PredicateBound::Concrete(_)));
    }

    #[test]
    fn no_where_clause_lifts_no_predicates() {
        let mut interner = Interner::new();
        let scope = scope_with(&mut interner);
        let preds = lift_first_fn("mod M\nfn f<T>(x: T) -> T { x }\n", &scope, &mut interner);
        assert!(preds.is_empty());
    }
}
