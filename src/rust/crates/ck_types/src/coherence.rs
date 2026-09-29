//! The project-global coherence table — `TY4a`'s front-loaded pass.
//!
//! Sibling to N2's effect-uniqueness
//! walk and to TY2's [`lift_signatures`](crate::lift_signatures): a
//! project-global, loader-agnostic, sequential pass that runs **before any
//! per-function check**. It collects every `impl Trait<Type, …>` in the build
//! closure into a `(TraitId, TypeId) → ImplId` map — the
//! strict-orphan coherence
//! key. A second registration for the same `(Trait, Type)` pair is
//! **E0709 duplicate impl**, citing both sites.
//!
//! Per the TY4 design,
//! `T is Trait` is then *one hash probe* in this table — no candidate ranking,
//! no overlap adjudication, no per-crate qualification. `TY4a` builds the table;
//! `TY4b`
//! consults it for predicate checking.
//!
//! **Cross-module trait resolution.** An impl head's trait name resolves through
//! [`lookup_trait`] — a per-module `scope.lookup` first, then the **project-global
//! trait roster** ([`Interner::trait_id`]) on a miss — so an app module's `impl
//! Add<Money<USD>, …>` binds the Prelude's `Add` (the one generic rule, no
//! Prelude special case). Trait names are project-globally unique (no shadowing,
//! `docs/traits.md` strict-orphan rule), so the fallback is unambiguous. A trait
//! name that resolves **nowhere** — or to a non-trait — is the hard error **E0753**
//! at the impl head (previously a silent drop that surfaced as a confusing E0728
//! at the call site). An *implementing-type* reference that does not resolve stays
//! fail-soft (contributes no row). The implementing type is the **first** type
//! argument (`impl Show<Point>` → `Point`); a scalar leaf is an ordinary declared
//! type with a real `TypeId` (`slice_primitives`), so `impl Add<i8, i8, i8>`
//! registers a row like any nominal and a primitive's trait satisfaction is a
//! plain table probe — since traits T-2 there is no name-keyed primitive-trait
//! fallback.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{ImplData, ImplId, Interner, ItemRef, TraitId, TypeId};
use ck_resolve::ProjectModuleTable;
use ck_syntax::{DeclHead, ImplDecl, NameToken, child_nodes};

use crate::Ty;
use crate::coherence_key::{
    MAX_INPUT_ARITY, SlotKey, TypeArity, input_slot_keys, trait_input_positions,
};
use crate::diag::{e0709, e0744, e0745, e0753_impl_head};
use crate::lift::lift_impl_head_arg;
use crate::signature::ParsedModule;
use crate::trait_methods::TraitMethodTable;

/// The traits CkLang **auto-derives** from a `composes` clause (`TY4c`,
/// traits-and-dispatch · Auto-derive):
/// `Equals` (field-by-field equality) and `Hash` (field-by-field hash-combine).
/// Every other trait (`Show`, `Ord`, …) requires an explicit `impl`. This is
/// **the one place** the derivable-trait set is named. Auto-derive is a separate
/// concern from primitive trait-satisfaction: since traits T-2 there is **no**
/// name-keyed primitive-trait table — a scalar leaf's `Equals`/`Ord`/… rows come
/// from `Prelude.ck`'s real `impl Equals<i8>` (…) coherence rows like any nominal,
/// never from a Rust `&[&str]` membership test.
pub(crate) const DERIVABLE_TRAITS: &[&str] = &["Equals", "Hash"];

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

/// The project-global coherence table: one [`ImplId`] per `(TraitId, TypeArity)`
/// key (`plan_coherence §1` — the input-position key, generalized from the old
/// single-subject `TypeId`). Read-only after [`build_coherence_table`] returns;
/// predicate checks only ever look up. Still **one hash probe, no solver, no
/// overlap ranking** — the key is merely wider.
#[derive(Default, Debug)]
pub struct ProjectCoherenceTable {
    rows: HashMap<(TraitId, TypeArity), ImplId>,
    /// The chosen impl's head, keyed by the same `(Trait, TypeArity)` key as
    /// [`rows`](Self::rows): its type arguments and the binders they name.
    heads: HashMap<(TraitId, TypeArity), ImplHead>,
}

/// One registered impl's head: what the method-call resolver binds a call
/// against, and what a call's instantiation of it is made of.
#[derive(Clone, Debug, Default)]
pub(crate) struct ImplHead {
    /// The head's **type arguments**, in source order (`[Celsius, Fahrenheit]`
    /// for `impl Convert<Celsius, Fahrenheit>`). The resolver (`TY5`) binds
    /// these positionally against the trait's type-parameter vars, so a method
    /// returning a non-primary parameter (`fn into(t: T) -> U`) types
    /// concretely. The first argument is the implementing type.
    pub(crate) args: Vec<Ty>,
    /// The binders the head names, in the order every method of the impl lists
    /// them first in its own signature (`crate::lift::decl_binders`): the
    /// `impl<T>` list, then each size bound by appearing in the head (`n` in
    /// `List<T, n>`). A call's instantiation of the impl is one value per
    /// binder (`impl_inst::HeadBinds::args`).
    pub(crate) binders: Vec<crate::lift::GenericParam>,
}

impl ProjectCoherenceTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The impl registered for `trait_id` over the single subject `ty` — the
    /// **one-input** probe (`plan_coherence §1`): `ty` fills the trait's lone key
    /// slot. The `TY4b` predicate check's `T is Trait` leaf is exactly this
    /// lookup (a relational/unary trait — `Ord`, `Equals`, `Show` — keys on one
    /// type). A genuinely multi-input operator trait is probed by
    /// [`Self::impl_for_inputs`] with the full operand list instead.
    #[must_use]
    pub fn impl_of(&self, trait_id: TraitId, ty: TypeId) -> Option<ImplId> {
        // A bare `TypeId` subject carries no value arguments — a head-only slot.
        self.impl_for_inputs(trait_id, &[SlotKey::head_only(ty)])
    }

    /// Whether `trait_id` is implemented over the single subject `ty` — the
    /// Boolean form of [`Self::impl_of`].
    #[must_use]
    pub fn implements(&self, trait_id: TraitId, ty: TypeId) -> bool {
        self.impl_of(trait_id, ty).is_some()
    }

    /// The impl registered for `trait_id` over the ordered input list `inputs` —
    /// the general **one hash probe** (`plan_coherence §7`): `inputs` are the
    /// [`SlotKey`]s (head constructor + concrete tags) filling the trait's input
    /// positions, in trait-parameter order. A one-input trait passes a single
    /// element; a binary-op trait the operand pair. An input arity beyond
    /// [`MAX_INPUT_ARITY`] cannot key, so it has no row (the population pass
    /// already diagnosed E0744).
    #[must_use]
    pub(crate) fn impl_for_inputs(&self, trait_id: TraitId, inputs: &[SlotKey]) -> Option<ImplId> {
        let key = TypeArity::from_slot_keys(inputs)?;
        self.rows.get(&(trait_id, key)).copied()
    }

    /// Every trait with a coherence row in which `type_id` fills **any** input
    /// position, in ascending [`TraitId`] order and each trait at most once. The
    /// method-call resolver (`TY5`) intersects this candidate set with "declares a
    /// method named `m`" to find the candidate trait(s) for `r.f(…)`, then narrows
    /// by the receiver-assignability check — so a looser "participates in any
    /// input" pre-filter is exact after that narrowing (and keeps `x.lt(y)` on a
    /// one-input `Ord<Money>` resolving).
    ///
    /// **The order is load-bearing** (owner mandate: "the binaries need to be byte
    /// comparable"). [`Self::rows`] is a `HashMap`, so its key sweep runs in
    /// `RandomState` order — a *different* order in every process. Two consumers
    /// read the head of this list:
    /// [`const_eval::resolve_method_impl`](crate::const_eval) takes the FIRST
    /// trait declaring the method at the arity, and its impl's fold result
    /// **becomes a `String<N>` byte width**; unsorted, two traits sharing a
    /// method name + arity make the same source compile to different bytes — and
    /// emit different diagnostics — run to run. Probed: with a rival `add`/arity-2
    /// trait added to the stdlib and the stdlib checked AS the app, `ckc check` on
    /// one unchanged directory emitted 0 `E0748`s in 11 of 20 processes and 5 in
    /// the other 9; the sizes it reports, 262144 and 16777216, are unreachable by
    /// addition, so the multiplying impl was the one selected. An *app* check
    /// against that stdlib shows nothing — the folds run on stdlib pages, whose
    /// diagnostics an app check does not surface. [`TraitId`] is a
    /// dense allocation index minted sequentially by `Interner::alloc_trait` as
    /// the loader walks pages in source order, so sorting on it is stable across
    /// processes — never a hash.
    #[must_use]
    pub fn traits_for(&self, type_id: TypeId) -> Vec<TraitId> {
        let mut candidates: Vec<TraitId> = Vec::new();
        for (trait_id, arity) in self.rows.keys() {
            if arity.contains(type_id) && !candidates.contains(trait_id) {
                candidates.push(*trait_id);
            }
        }
        candidates.sort_unstable();
        candidates
    }

    /// The chosen `impl`'s head for `(trait_id, inputs)`: its type arguments in
    /// source order (`[Celsius, Fahrenheit]` for `impl Convert<Celsius,
    /// Fahrenheit>`) and the binders they name. The method-call resolver (`TY5`)
    /// binds the arguments positionally against the trait's type-parameter
    /// vars, so a method naming a non-primary parameter types concretely, and
    /// reads the binders off the operands (`crate::impl_inst`). `None` when no
    /// row exists.
    pub(crate) fn head_for(&self, trait_id: TraitId, inputs: &[SlotKey]) -> Option<&ImplHead> {
        TypeArity::from_slot_keys(inputs).and_then(|key| self.heads.get(&(trait_id, key)))
    }

    /// Register one impl row directly, with its head type arguments. Test-only:
    /// the method-call resolver's unit tests need a coherence row without a
    /// full CST/resolve pass (the real registrar is [`build_coherence_table`]),
    /// mirroring `FieldTypeTable::insert_for_test` and its `payload` twin.
    #[cfg(test)]
    pub(crate) fn insert_for_test(
        &mut self,
        trait_id: TraitId,
        inputs: &[TypeId],
        impl_id: ImplId,
        head: ImplHead,
    ) {
        let key = TypeArity::from_ids(inputs).expect("test arity ≤ MAX_INPUT_ARITY");
        self.rows.insert((trait_id, key), impl_id);
        self.heads.insert((trait_id, key), head);
    }

    /// Does the concrete type `ty` satisfy `trait_id`? The `TY4c` generalization
    /// of [`Self::implements`] over a whole [`Ty`] (not just a [`TypeId`]):
    ///
    /// - a [`Ty::Nominal`] is one row probe — present → [`Satisfies::Yes`],
    ///   absent → [`Satisfies::No`] (the strict-orphan rule makes this exact:
    ///   one impl or none). **A scalar leaf is an ordinary nominal here** (traits
    ///   T-2): its `Equals`/`Ord`/`Add`/… come from `Prelude.ck`'s real
    ///   `impl Equals<i8>` (…) coherence rows, probed by this same lookup — there
    ///   is no Rust name-keyed primitive-trait fallback and no leaf special case;
    /// - anything else (a union, a function, a fail-soft `Unknown`, a `Var`) is
    ///   [`Satisfies::Unknown`] — undecidable here, fail-soft.
    #[must_use]
    pub fn decide(&self, trait_id: TraitId, ty: &Ty, _interner: &Interner) -> Satisfies {
        match ty {
            Ty::Nominal { id, .. } => {
                if self.implements(trait_id, *id) {
                    Satisfies::Yes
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
///
/// The `trait_methods` table is read (never mutated) to derive each trait's
/// **input positions** — which of its type parameters appear in a method's
/// operand/parameter position (`plan_traits §1a`). Those positions determine the
/// impl's [`TypeArity`] key; the table must therefore be built **before** this
/// pass (the driver orders `build_trait_methods` first).
#[must_use]
pub fn build_coherence_table<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    trait_methods: &TraitMethodTable,
    interner: &mut Interner,
    glyph_methods: crate::lift::GlyphMethods<'_>,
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
                    trait_methods,
                    interner,
                    &mut table,
                    &mut diagnostics,
                    glyph_methods,
                );
            }
        }
    }
    // Phase 2 — auto-derives. A `data … composes Equals` / `composes Hash` with
    // no explicit `impl` registers an ordinary coherence row here, so a
    // `T is Equals` predicate probe and a duplicate-user-impl E0709 both fall
    // out of the same machine (TY4 · auto-derive is body generation).
    //
    // This used to say the derived **body** was "deferred with the instantiation
    // set (no code-gen consumer yet); the *row* is what TY4c needs" — and that
    // reasoning is what made `record Pt composes Equals` a lie the front end
    // told. A row with no body is not a deferral, it is a promise nothing keeps:
    // the `ImplId` allocated below carries a span and no methods, which is
    // enough for `T is Equals` to answer Yes, so `p == q` resolved and `ckc
    // check` called the program CLEAN — and codegen then found no `FnId` behind
    // it and died on `unsupported Floor IR form`, at the one surface an author
    // reaches last.
    //
    // A derive owes a BODY, and `plan_traits.md` §3 fixes what kind: "there is
    // no compiler-level `==`", so it owes a real, hand-writable impl. `record`
    // is therefore no longer handled here at all — `ck_load::derive` expands it
    // source-to-source before this pass runs and CONSUMES the `Equals` token
    // from the clause, so a derived record arrives here as a plain record plus
    // an ordinary `impl` that phase 1 above has already registered. What still
    // reaches this loop is the `data` arm (and any record whose fields put it
    // out of the derive's reach), which keeps the bodyless row and the
    // behaviour it always had.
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
        // A derivable trait (`Equals` / `Hash`) is single-type-parameter over the
        // implementing type, so it fills exactly one input slot — the key is the
        // one-element `[type_id]` arity.
        let key = TypeArity::from_ids(&[type_id]).expect("arity 1 ≤ MAX_INPUT_ARITY");
        if let Some(&prior) = table.rows.get(&(trait_id, key)) {
            let prior_span = interner.impl_data(prior).span;
            let type_name = interner
                .resolve(interner.type_data(type_id).name)
                .to_owned();
            diagnostics.push(e0709(text, &type_name, trait_tok.span, prior_span));
        } else {
            // The impl's only type argument is the type itself — the receiver slot
            // a derived method binds.
            table.rows.insert((trait_id, key), impl_id);
            table.heads.insert(
                (trait_id, key),
                ImplHead {
                    args: vec![Ty::nominal(type_id, Vec::new())],
                    binders: Vec::new(),
                },
            );
        }
    }
}

/// Resolve one impl's `(Trait, TypeArity)` key and register it, or fire E0709 on
/// a duplicate. The key carries the head `TypeId`s of the trait's **input
/// positions** (`plan_traits §1a`) — `Add<i8, f32, f32>` keys `[i8, f32]`, its
/// `R` output never in the key. Fail-soft: an unresolvable trait, or any input
/// position whose type does not resolve to a nominal head, contributes no row.
/// An input arity beyond [`MAX_INPUT_ARITY`] is the hard error **E0744**.
/// Enforce the named-tuple **seal** (`plan_values_02.md` §2a, debt #13) over an
/// impl head's lifted type arguments: a `Ty::NamedTuple` at ANY position can
/// never be a trait's type argument, so it fires **E0745** — one per offending
/// argument, spanned at the arg (its CST span from a second `type_args()` walk
/// zipped with the lifts), noting the trait reference. Returns `true` when at
/// least one argument was sealed, so the caller registers no row. A TYPE-KIND
/// match — never a CST label probe; a positional `Ty::Tuple` head is a
/// different, silently-unsupported shape.
fn seal_named_tuple_heads(
    type_args: &[Ty],
    impl_decl: ImplDecl<'_>,
    trait_id: TraitId,
    trait_ref: ck_span::Span,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let mut sealed = false;
    for (arg, tref) in type_args.iter().zip(impl_decl.type_args()) {
        if matches!(arg, Ty::NamedTuple(_)) {
            let trait_name = interner.resolve(interner.trait_data(trait_id).name);
            diagnostics.push(e0745(trait_name, tref.node().span, trait_ref));
            sealed = true;
        }
    }
    sealed
}

#[allow(clippy::too_many_arguments)] // the impl registrar threads the impl decl, its source/scope, the three project tables (trait methods, coherence, interner), the diagnostic sink, and the content-driven glyph→method map the symbolic value-arg lift reads.
fn register_impl(
    impl_decl: ImplDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    trait_methods: &TraitMethodTable,
    interner: &mut Interner,
    table: &mut ProjectCoherenceTable,
    diagnostics: &mut Vec<Diagnostic>,
    glyph_methods: crate::lift::GlyphMethods<'_>,
) {
    let Some(trait_tok) = impl_decl.trait_name() else {
        return;
    };
    let Some(trait_id) = lookup_trait(trait_tok, src, scope, interner) else {
        // The impl head names no trait — anywhere in the closure — or names a
        // non-trait. Diagnose it here (E0753) instead of silently dropping the
        // row: a dropped row surfaced only as a puzzling E0728 at the operator /
        // method call site. This is the impl-head twin of the `composes` check.
        diagnostics.push(e0753_impl_head(trait_tok.text(src), trait_tok.span));
        return;
    };
    let span = trait_tok.span;
    // Lift the impl head's type arguments (`<i8, f32, f32>` for `impl Add<i8,
    // f32, f32>`) so the method-call resolver can bind a method's non-primary
    // type parameters positionally, and so the input positions can be projected
    // out. Lifted under the impl's own binders, so `T` in `impl<T> Holder<Box<T>,
    // T>` is its `Ty::Var` (R10). The variables are the head's own: a call binds
    // them by structure, never by number.
    let mut next_var = 0;
    let binders = crate::lift::decl_binders(impl_decl.node(), src, scope, interner, &mut next_var);
    let type_args: Vec<Ty> = impl_decl
        .type_args()
        .map(|tref| lift_impl_head_arg(tref, glyph_methods, src, scope, interner, &binders))
        .collect();
    // The named-tuple seal (`plan_values_02.md` §2a, debt #13): a sealed
    // `Ty::NamedTuple` impl-head type-arg fires E0745 and registers no row.
    if seal_named_tuple_heads(&type_args, impl_decl, trait_id, span, interner, diagnostics) {
        return;
    }
    // The trait's input positions (indices into its type parameters that appear
    // in a method operand position); each position's [`SlotKey`] — head
    // constructor + concrete tags — is a key slot.
    let input_positions = trait_input_positions(trait_methods, trait_id);
    let trait_name = interner
        .resolve(interner.trait_data(trait_id).name)
        .to_owned();
    if crate::impl_inst::refuse_impl_binders(
        impl_decl,
        (&binders, &type_args, &input_positions),
        (src, &trait_name),
        diagnostics,
    ) {
        return;
    }
    let Some(input_keys) = input_slot_keys(&type_args, &input_positions) else {
        // A fail-soft input position (no nominal head) — no row, like an
        // unresolvable subject under the old single-`TypeId` key.
        return;
    };
    if input_keys.len() > MAX_INPUT_ARITY {
        let trait_name = interner
            .resolve(interner.trait_data(trait_id).name)
            .to_owned();
        diagnostics.push(e0744(&trait_name, input_keys.len(), span));
        return;
    }
    let key = TypeArity::from_slot_keys(&input_keys).expect("arity ≤ MAX checked above");
    // The E0709 message names the implementing type — the first input head (the
    // classic subject). `input_positions` is never empty (it falls back to `[0]`)
    // and every entry resolved to a head, so `input_keys` is non-empty here.
    let subject = input_keys[0].head();
    let impl_id = interner.alloc_impl(ImplData {
        trait_id,
        ty: subject,
        span,
    });
    if let Some(&prior) = table.rows.get(&(trait_id, key)) {
        // Strict-orphan violation: keep the first registration, report the
        // second. The first impl's span is the secondary label.
        let prior_span = interner.impl_data(prior).span;
        let trait_name = interner
            .resolve(interner.trait_data(trait_id).name)
            .to_owned();
        let type_name = interner
            .resolve(interner.type_data(subject).name)
            .to_owned();
        diagnostics.push(e0709(&trait_name, &type_name, span, prior_span));
    } else {
        table.rows.insert((trait_id, key), impl_id);
        table.heads.insert(
            (trait_id, key),
            ImplHead {
                args: type_args,
                binders,
            },
        );
        bind_impl_method_bodies(impl_decl, impl_id, src, interner);
    }
}

/// T-1b: bind the winning impl's method bodies to its `ImplId`. Each method's
/// `FnId` was minted at N1 (keyed by its name span); the registry `(ImplId,
/// method) → FnId` is the bridge a resolved `MethodCall` crosses to reach its
/// concrete body. Only the winning impl registers. Extracted so
/// [`register_impl`] stays under the R4 function cap.
fn bind_impl_method_bodies(
    impl_decl: ImplDecl<'_>,
    impl_id: ImplId,
    src: &str,
    interner: &mut Interner,
) {
    for method in impl_decl.methods() {
        if let Some(name_tok) = method.name() {
            let method_sym = interner.intern(name_tok.text(src));
            if let Some(fn_id) = interner.impl_method_fn(name_tok.span) {
                interner.register_impl_method(impl_id, method_sym, fn_id);
            }
        }
    }
}

/// Resolve a trait-name token to its [`TraitId`] — the **one generic rule** every
/// trait reference (impl head, `composes` clause, trait-method-table build) shares.
/// A per-module `scope.lookup` first, so a module that declares its own trait binds
/// it locally; then, on a scope miss, the **project-global trait roster**
/// ([`Interner::trait_id`]), so a reference written where its trait lives in another
/// unit binds the one canonical id (an app module's `impl Add<Money<USD>, …>` over
/// the Prelude's `Add`). No shadowing (trait names are project-globally unique —
/// `docs/traits.md` strict-orphan rule), so the fallback is unambiguous. `None` for
/// a name that resolves to a non-trait in scope, or to nothing anywhere (the caller
/// decides whether that is fail-soft or E0753).
pub(crate) fn lookup_trait(
    tok: NameToken,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> Option<TraitId> {
    let sym = interner.intern(tok.text(src));
    match scope.lookup(sym) {
        Some(entry) => match entry.item {
            ItemRef::Trait(id) => Some(id),
            _ => None,
        },
        None => interner.trait_id(sym),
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
#[path = "coherence_tests.rs"]
mod tests;

/// The one test that must stay INLINE. Architectural rule P2 forbids a scalar
/// spelling (`"i8"`, …) in production code, and it classifies production as
/// "everything in a `crates/*/src` file before its first `#[cfg(test)]`" — a
/// `#[path]`-included sibling has no such marker, so its whole text reads as
/// production. This acceptance row must name a leaf to look it up, so it lives
/// behind an inline `#[cfg(test)]` where P2's splitter can see it. The rest of
/// the suite moved to `coherence_tests.rs` to hold this file under its R3 cap.
#[cfg(test)]
mod scalar_leaf_tests {
    use ck_hir::{Interner, ItemRef};
    use ck_span::FileId;

    use super::build_coherence_table;
    use crate::trait_methods::TraitMethodTable;

    /// The `slice_primitives` acceptance row: an `impl Add<i8, i8, i8>` on a
    /// declared scalar leaf registers an ORDINARY `(TraitId, TypeId)`
    /// coherence row — the leaf's real `TypeId`, no key widening, no
    /// primitive-subject skip (this dissolves the traits tier's coherence-key
    /// problem — `plan_traits.md`).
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
            // `trait Add { }` declares no method, so the key falls back to the
            // classic single-subject `[0]` — an empty method table suffices.
            &TraitMethodTable::new(),
            &mut interner,
            // No symbolic value-expression impl head here — an empty glyph map.
            &[],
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
}
