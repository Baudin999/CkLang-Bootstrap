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

use crate::Ty;
use crate::diag::e0709;
use crate::lift::lift_required_type_ref;
use crate::signature::ParsedModule;

/// The traits CkLang **auto-derives** from a `composes` clause (`TY4c`,
/// [traits-and-dispatch · Auto-derive](../../../../docs/impl/type-system/traits-and-dispatch.md#auto-derive)):
/// `Equals` (field-by-field equality) and `Hash` (field-by-field hash-combine).
/// Every other trait (`Show`, `Ord`, …) requires an explicit `impl`. This is
/// **the one place** the derivable-trait set is named; the same set is the
/// language-defined primitive-trait set ([`PRIMITIVE_TRAITS`]).
pub(crate) const DERIVABLE_TRAITS: &[&str] = &["Equals", "Hash"];

/// The traits every **primitive** (`Int`, the fixed-width numerics, `Bool`,
/// `Char`, and the `String` / `EmptyString` split) satisfies **by language
/// definition**, not by any user `impl`
/// ([TY4 · primitives are language-defined rows](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#primitives-are-language-defined-rows-in-the-coherence-table)).
/// THE ONE PLACE the primitive-trait list lives: a new primitive, or a new
/// trait primitives should satisfy, is added here and nowhere else. Identical to
/// [`DERIVABLE_TRAITS`] today (a primitive satisfies exactly what a record can
/// auto-derive); the two are named separately because they answer different
/// questions and the stdlib pass may grow them apart.
const PRIMITIVE_TRAITS: &[&str] = &["Equals", "Hash"];

/// A three-valued coherence answer — the result of asking "does this concrete
/// type satisfy this trait?" ([`ProjectCoherenceTable::decide`]).
///
/// `Unknown` is the fail-soft middle: the pair is *not decidable* at this slice
/// (a primitive against a non-language-defined trait, a fail-soft `Ty::Unknown`
/// receiver, …). A caller treats `Unknown` like the TY2 `Ty::Unknown`
/// short-circuit — neither satisfied nor a diagnosed failure — so an upstream
/// error is never doubled and a not-yet-modelled case never wrongly rejects.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Satisfies {
    /// The pair is implemented (a coherence row, or a language-defined primitive
    /// row).
    Yes,
    /// The pair is decidably **not** implemented (a nominal with no row).
    No,
    /// Undecidable at this slice — fail-soft, no diagnostic.
    Unknown,
}

/// The project-global coherence table: one [`ImplId`] per `(TraitId, TypeId)`
/// pair. Read-only after [`build_coherence_table`] returns; predicate checks
/// only ever look up.
#[derive(Default, Debug)]
pub struct ProjectCoherenceTable {
    rows: HashMap<(TraitId, TypeId), ImplId>,
    /// The chosen impl's **type arguments**, in source order (`[Celsius,
    /// Fahrenheit]` for `impl Convert<Celsius, Fahrenheit>`), keyed by the same
    /// `(Trait, Type)` pair as [`rows`](Self::rows). The method-call resolver
    /// (`TY5`) binds these positionally against the trait's type-parameter vars,
    /// so a method returning a non-primary parameter (`fn into(t: T) -> U`) types
    /// concretely. The first argument is the implementing type (the row key's
    /// `TypeId`); the rest are the trait's remaining type parameters.
    impl_type_args: HashMap<(TraitId, TypeId), Vec<Ty>>,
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

    /// Every trait with a coherence row for `type_id`, in unspecified order.
    /// The method-call resolver (`TY5`) intersects this set with "declares a
    /// method named `m`" to find the candidate trait(s) for `r.f(…)`. The
    /// strict-orphan rule guarantees one row per `(Trait, Type)`, so a trait
    /// appears at most once.
    #[must_use]
    pub fn traits_for(&self, type_id: TypeId) -> Vec<TraitId> {
        self.rows
            .keys()
            .filter(|(_, ty)| *ty == type_id)
            .map(|(trait_id, _)| *trait_id)
            .collect()
    }

    /// The chosen `impl`'s type arguments for `(trait_id, type_id)`, in source
    /// order — `[Celsius, Fahrenheit]` for `impl Convert<Celsius, Fahrenheit>`.
    /// Empty when no row exists or the impl head carried no type arguments. The
    /// method-call resolver (`TY5`) binds these positionally against the trait's
    /// type-parameter vars so a method naming a non-primary parameter types
    /// concretely; the first argument is the implementing type.
    #[must_use]
    pub(crate) fn type_args_for(&self, trait_id: TraitId, type_id: TypeId) -> &[Ty] {
        self.impl_type_args
            .get(&(trait_id, type_id))
            .map_or(&[], Vec::as_slice)
    }

    /// Does the concrete type `ty` satisfy `trait_id`? The `TY4c` generalization
    /// of [`Self::implements`] over a whole [`Ty`] (not just a [`TypeId`]):
    ///
    /// - a [`Ty::Nominal`] is one row probe — present → [`Satisfies::Yes`],
    ///   absent → [`Satisfies::No`] (the strict-orphan rule makes this exact:
    ///   one impl or none);
    /// - a **scalar leaf** without a user impl row (and `String` /
    ///   `EmptyString`, until the values slice) falls back to the
    ///   [`PRIMITIVE_TRAITS`] membership test — a language-defined row. A leaf
    ///   against a non-language-defined trait is [`Satisfies::Unknown`] (the
    ///   prelude's scalar impls have not landed, so we cannot say `No`);
    /// - anything else (a union, a function, a fail-soft `Unknown`, a `Var`) is
    ///   [`Satisfies::Unknown`] — undecidable here, fail-soft.
    #[must_use]
    pub fn decide(&self, trait_id: TraitId, ty: &Ty, interner: &Interner) -> Satisfies {
        match ty {
            Ty::Nominal { id, .. } => {
                if self.implements(trait_id, *id) {
                    Satisfies::Yes
                } else if interner.is_leaf(*id) || interner.is_string_or_empty(*id) {
                    // A scalar leaf — OR `String`/`EmptyString`, whose `composes`
                    // clauses are trimmed until the traits slice (owned debt #3,
                    // recognized by the well-known id, never a name) — without a
                    // user impl row: the language-defined primitive rows
                    // (`Equals`/`Hash`) still hold; any other trait is
                    // undecidable until the prelude's impls land (a user
                    // `impl Trait for i8` now registers an ordinary row and is
                    // caught by the arm above).
                    let name = interner.resolve(interner.trait_data(trait_id).name);
                    if PRIMITIVE_TRAITS.contains(&name) {
                        Satisfies::Yes
                    } else {
                        Satisfies::Unknown
                    }
                } else {
                    Satisfies::No
                }
            }
            _ => Satisfies::Unknown,
        }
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
    // Phase 1 — user impls. Walked first so that a later auto-derive of the same
    // `(Trait, Type)` pair sees the user's prior registration and reports the
    // collision against it (E0709), not the other way round.
    let pages: Vec<ParsedModule<'a>> = pages.into_iter().collect();
    for page in &pages {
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
    // Phase 2 — auto-derives. A `record … composes Equals` / `composes Hash`
    // with no explicit `impl` synthesizes one, registered here as an ordinary
    // coherence row so a `T is Equals` predicate probe and a duplicate-user-impl
    // E0709 both fall out of the same machine ([TY4 · auto-derive is body
    // generation](../../../../docs/impl/type-system/TY4-constraints-and-coherence.md#auto-derive-is-body-generation-not-a-new-typing-path)).
    // The derived **body** is deferred with the instantiation set (no code-gen
    // consumer yet); the *row* is what TY4c needs.
    for page in &pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            let (name_tok, composed) = match DeclHead::from_node(node) {
                Some(DeclHead::Record(record)) => {
                    (record.name(), record.composed_traits().collect::<Vec<_>>())
                }
                // A `data … composes Equals` auto-derives tag-then-payload; its
                // parent type takes a derived row exactly like a record's.
                Some(DeclHead::Data(data)) => {
                    (data.name(), data.composed_traits().collect::<Vec<_>>())
                }
                _ => continue,
            };
            register_derives(
                name_tok,
                &composed,
                page.src,
                scope,
                interner,
                &mut table,
                &mut diagnostics,
            );
        }
    }
    (table, diagnostics)
}

/// Whether a composed trait spelled `name` is one CkLang auto-derives
/// ([`DERIVABLE_TRAITS`]). Public to the crate so the `TY4c` field-rules pass
/// reuses the same single source for "does this `composes` trigger a derive?".
#[must_use]
pub(crate) fn is_derivable(name: &str) -> bool {
    DERIVABLE_TRAITS.contains(&name)
}

/// Register the auto-derived impls for one `record` / `data` declaration's
/// `composes` clause (its `name_tok` + the collected composed-trait tokens).
/// Each composed trait that is [`is_derivable`] and resolves to a [`TraitId`]
/// contributes a `(Trait, Type)` row; a pair already present (a user `impl`, or
/// the same trait composed twice) fires **E0709** at the `composes` token,
/// citing the prior site. A non-derivable composed trait (`Show`, a field-only
/// trait like `Identified`) registers no row — it contributes fields, not a
/// behavior impl.
fn register_derives(
    name_tok: Option<NameToken>,
    composed: &[NameToken],
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
    table: &mut ProjectCoherenceTable,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(name_tok) = name_tok else {
        return;
    };
    let Some(type_id) = lookup_type(name_tok, src, scope, interner) else {
        return;
    };
    for &trait_tok in composed {
        let text = trait_tok.text(src);
        if !is_derivable(text) {
            continue;
        }
        let Some(trait_id) = lookup_trait(trait_tok, src, scope, interner) else {
            continue;
        };
        let impl_id = interner.alloc_impl(ImplData {
            trait_id,
            ty: type_id,
            span: trait_tok.span,
        });
        if let Some(&prior) = table.rows.get(&(trait_id, type_id)) {
            let prior_span = interner.impl_data(prior).span;
            let type_name = interner
                .resolve(interner.type_data(type_id).name)
                .to_owned();
            diagnostics.push(e0709(text, &type_name, trait_tok.span, prior_span));
        } else {
            // A derivable trait (`Equals` / `Hash`) is single-type-parameter
            // over the implementing type, so the impl's only type argument is
            // the type itself — the receiver slot a derived method binds.
            table.rows.insert((trait_id, type_id), impl_id);
            table
                .impl_type_args
                .insert((trait_id, type_id), vec![Ty::nominal(type_id, Vec::new())]);
        }
    }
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
        // Lift the impl head's type arguments (`<Celsius, Fahrenheit>`) so the
        // method-call resolver can bind a method's non-primary type parameters
        // positionally. Lifted with no generic binders — a v0 impl head names
        // concrete types; a free type variable there fail-softs to `Unknown`.
        let type_args: Vec<Ty> = impl_decl
            .type_args()
            .map(|tref| lift_required_type_ref(tref, src, scope, interner, &[]))
            .collect();
        table.rows.insert((trait_id, ty), impl_id);
        table.impl_type_args.insert((trait_id, ty), type_args);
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
    // A scalar leaf is a declared type with a real `TypeId`, always in scope
    // via the well-known registry — so `impl Add<i8, i8, i8>` registers an
    // ordinary coherence row, the same key as any nominal (slice_primitives).
    if let Some(leaf) = interner.well_known_scalar(sym) {
        return Some(leaf);
    }
    match scope.lookup(sym)?.item {
        ItemRef::Type(id) => Some(id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::{TraitData, TypeData};
    use ck_span::{BytePos, FileId, Span};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    /// The `slice_primitives` acceptance row: an `impl Add<i8, i8, i8>` on a
    /// declared scalar leaf registers an ORDINARY `(TraitId, TypeId)`
    /// coherence row — the leaf's real `TypeId`, no key widening, no
    /// primitive-subject skip (this dissolves `slice_traits` decision 1).
    #[test]
    fn impl_on_a_scalar_leaf_registers_an_ordinary_row() {
        let src = "mod M
trait Add { }
impl Add<i8, i8, i8> { }
";
        let out = ck_parser::parse(FileId(0), ck_lex::lex(FileId(0), src));
        assert!(out.diagnostics.is_empty(), "parse: {:?}", out.diagnostics);
        let mut interner = Interner::new();
        crate::scalar::tests::register_test_leaves(&mut interner);
        let linked = ck_resolve::link_project(
            [ck_resolve::ModuleFile {
                tree: &out.tree,
                src,
                role: ck_resolve::FileRole::Impl,
            }],
            &mut interner,
        );
        let (table, diags) = build_coherence_table(
            [crate::ParsedModule {
                tree: &out.tree,
                src,
                module: linked.file_modules[0],
            }],
            &linked.modules,
            &mut interner,
        );
        assert!(diags.is_empty(), "coherence diags: {diags:?}");
        let i8_leaf = {
            let sym = interner.intern("i8");
            interner.well_known_scalar(sym).expect("i8 leaf registered")
        };
        let add = interner.intern("Add");
        let scope = linked.modules.scope(linked.file_modules[0]).unwrap();
        let ItemRef::Trait(add_id) = scope.lookup(add).unwrap().item else {
            panic!("Add resolves to a trait");
        };
        assert!(
            table.implements(add_id, i8_leaf),
            "the scalar-leaf impl registers an ordinary coherence row"
        );
    }

    /// An interner carrying a `trait Equals`, a `trait Show`, and a
    /// `record Cat`, plus a coherence table with `Show` implemented for `Cat`.
    fn fixture() -> (Interner, ProjectCoherenceTable, TraitId, TraitId, TypeId) {
        let mut interner = Interner::new();
        let equals = interner.intern("Equals");
        let equals_id = interner.alloc_trait(TraitData {
            name: equals,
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
        let mut table = ProjectCoherenceTable::new();
        let impl_id = interner.alloc_impl(ImplData {
            trait_id: show_id,
            ty: cat_id,
            span: span(),
        });
        table.rows.insert((show_id, cat_id), impl_id);
        (interner, table, equals_id, show_id, cat_id)
    }

    #[test]
    fn non_primary_type_parameter_binds_from_the_impl_arguments() {
        use crate::TypeVarId;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::trait_methods::{TraitMethodSig, TraitMethodTable};

        // `trait Convert<T, U> { fn into(t: T) -> U }`, `record Celsius`,
        // `record Fahrenheit`, and `impl Convert<Celsius, Fahrenheit>`. The
        // coherence row's type arguments are `[Celsius, Fahrenheit]`, keyed by
        // the implementing type `Celsius`.
        let mut interner = Interner::new();
        let convert_name = interner.intern("Convert");
        let convert = interner.alloc_trait(TraitData {
            name: convert_name,
            span: span(),
        });
        let celsius_name = interner.intern("Celsius");
        let celsius = interner.alloc_type(TypeData {
            name: celsius_name,
            span: span(),
        });
        let fahrenheit_name = interner.intern("Fahrenheit");
        let fahrenheit = interner.alloc_type(TypeData {
            name: fahrenheit_name,
            span: span(),
        });
        let into = interner.intern("into");

        // `T = Var(1)` (primary, the receiver slot), `U = Var(2)` (the return).
        let (var_t, var_u) = (TypeVarId(1), TypeVarId(2));
        let mut methods = TraitMethodTable::new();
        methods.insert_for_test(
            convert,
            TraitMethodSig {
                name: into,
                name_span: span(),
                params: vec![Ty::Var(var_t)],
                ret: Ty::Var(var_u),
                primary_var: Some(var_t),
                type_param_vars: vec![var_t, var_u],
                recv_param_span: span(),
            },
        );

        let mut table = ProjectCoherenceTable::new();
        let impl_id = interner.alloc_impl(ImplData {
            trait_id: convert,
            ty: celsius,
            span: span(),
        });
        table.rows.insert((convert, celsius), impl_id);
        table.impl_type_args.insert(
            (convert, celsius),
            vec![
                Ty::nominal(celsius, Vec::new()),
                Ty::nominal(fahrenheit, Vec::new()),
            ],
        );

        // `c.into()` on a `Celsius` receiver: arity 1 (just the receiver). It
        // resolves through `Convert`, and the return `U` must bind to the impl's
        // second type argument `Fahrenheit` — not the trait-internal `Var(2)`,
        // and not the fail-soft `Unknown`.
        let resolution = resolve_method_call(
            &Ty::nominal(celsius, Vec::new()),
            into,
            1,
            &table,
            &methods,
            &[],
        );
        let MethodResolution::Resolved { trait_id, ret, .. } = resolution else {
            panic!("expected a resolved method, got a non-resolved outcome");
        };
        assert_eq!(trait_id, convert);
        assert_eq!(
            ret,
            Ty::nominal(fahrenheit, Vec::new()),
            "the non-primary return parameter `U` must bind to the impl's `Fahrenheit`"
        );
    }

    #[test]
    fn decide_nominal_is_yes_with_a_row_no_without() {
        let (interner, table, equals_id, show_id, cat_id) = fixture();
        let cat = Ty::nominal(cat_id, Vec::new());
        // `Show` has a row for `Cat`; `Equals` does not — the strict-orphan rule
        // makes the absence a decided `No`, not undecidable.
        assert_eq!(table.decide(show_id, &cat, &interner), Satisfies::Yes);
        assert_eq!(table.decide(equals_id, &cat, &interner), Satisfies::No);
    }

    #[test]
    fn decide_primitive_satisfies_only_language_defined_traits() {
        let (mut interner, table, equals_id, show_id, _) = fixture();
        crate::scalar::tests::register_test_leaves(&mut interner);
        let int = crate::scalar::default_int_ty(&interner);
        // Every scalar leaf satisfies `Equals` by language definition; a leaf
        // against a non-language-defined trait (`Show`) with no user impl row
        // is undecidable, not `No` (the prelude's impls have not landed).
        assert_eq!(table.decide(equals_id, &int, &interner), Satisfies::Yes);
        assert_eq!(table.decide(show_id, &int, &interner), Satisfies::Unknown);
        // `String` (values V4 — an ordinary nominal, recognized by the
        // well-known id) keeps the language-defined primitive-trait fallback
        // until the traits slice lands its `composes` clauses (owned debt #3).
        let string_name = interner.intern("String");
        let string_id = interner.alloc_type(ck_hir::TypeData {
            name: string_name,
            span: ck_span::Span::new(ck_span::FileId(0), ck_span::BytePos(0), ck_span::BytePos(0)),
        });
        interner.register_string_id(string_id);
        assert_eq!(
            table.decide(equals_id, &Ty::nominal(string_id, vec![]), &interner),
            Satisfies::Yes
        );
    }

    #[test]
    fn decide_non_concrete_is_unknown() {
        let (interner, table, equals_id, _, _) = fixture();
        // A union / fail-soft receiver has no single type identity to probe.
        assert_eq!(
            table.decide(equals_id, &Ty::Unknown, &interner),
            Satisfies::Unknown
        );
        assert_eq!(
            table.decide(equals_id, &Ty::Unit, &interner),
            Satisfies::Unknown
        );
    }

    #[test]
    fn traits_for_lists_every_trait_with_a_row_and_nothing_else() {
        let (interner, table, _equals_id, show_id, cat_id) = fixture();
        // `Show` is implemented for `Cat`; nothing else is.
        assert_eq!(table.traits_for(cat_id), vec![show_id]);
        // A type with no coherence row yields an empty candidate set.
        let dog = {
            let mut i = interner;
            let dog = i.intern("Dog");
            i.alloc_type(TypeData {
                name: dog,
                span: span(),
            })
        };
        assert!(table.traits_for(dog).is_empty());
    }

    #[test]
    fn is_derivable_names_only_equals_and_hash() {
        assert!(is_derivable("Equals"));
        assert!(is_derivable("Hash"));
        assert!(!is_derivable("Show"));
        assert!(!is_derivable("Ord"));
    }
}
