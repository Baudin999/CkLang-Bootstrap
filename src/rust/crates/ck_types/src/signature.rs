//! The signature pre-pass — TY2's first phase.
//!
//! Mirrors the shape of N2's effect-uniqueness walk: a project-global,
//! loader-agnostic, sequential pass that runs **before any body is walked**.
//! Its output is a [`SignatureTable`] the per-body walk reads when it
//! synthesizes the type of an item reference (`Item(ItemRef::Fn(_))` →
//! `Fn(params) -> ret`).
//!
//! Forward references are absorbed here: by the time any body walks, every
//! reachable callee has a known `Fn`-shape `Ty`. Unsupported / unresolved type
//! positions lift to [`Ty::Unknown`] silently — N3 / N4 already diagnosed the
//! ill-formed source.
//!
//! Module `const` annotations lift here too: each `const`'s declared
//! ascription becomes the `Ty` the body walker synthesizes for a reference to
//! it (`Item(ItemRef::Const(_))`), so a const ref is typed by its declaration
//! exactly as the literal the driver folds it to would be — Law 2, no carve-out
//! for the const case.
//!
//! Effect operations (`OpId`) lift here too, from the `effect` body, by the
//! same law a `fn` lifts by: a call `File::read(path, n)` is typed by the
//! operation it names, never by the provider that services it
//! (`docs/10-effects.md`). An operation whose signature does not lift reads as
//! `Ty::Unknown` at the reference, the fail-soft sentinel.
//!
//! **TY3 extension — generic parameters.** A `fn map<A, B>(…)` allocates one
//! [`TypeVarId`] per **type** binder in declaration order; the [`FnSignature`]
//! records the list, and parameter / return types lift with the binder map so a
//! path head named `A` becomes [`Ty::Var`] instead of falling through to the
//! nominal lookup. A non-generic `fn` allocates zero `TypeVarId`s and its
//! signature carries an empty `type_params` list — pre-TY3 behavior verbatim.
//!
//! A binder is a type binder **iff it carries no `: Type` ascription**. The same
//! `<…>` production every declaration uses admits `fn f<n: Size>(…)`, and that
//! binder binds a VALUE: it draws no type variable. A fn binds no size, so the
//! checker refuses it (E0768, `param_bound`) and binds nothing: the binder
//! list drops it, so the signature's uses of it lift as the unbound names they
//! are, and the refusal stays that cause's one diagnostic. This pass used
//! to allocate one unconditionally, because
//! `FnDecl::generic_params()` yielded bare name tokens and discarded the
//! ascription the parser had already produced — so a `fn`'s size binder became a
//! type variable, and the diagnostics downstream said "type parameter" about a
//! number. A type declaration never had that bug; it read `ParamKind` off its
//! own list. The asymmetry, not the `fn` case, was the defect.
//!
//! **The binder scope NESTS.** A method's map is its enclosing `impl` head's
//! binders followed by its own: `impl Collection<List<Int, n>, Int>` binds `n`,
//! and every signature inside it may spell it. A pass that read only the
//! method's own list saw those as free.

use std::collections::HashMap;

use ck_hir::{ConstId, FnId, Interner, ItemRef, ModuleScope, OpId};
use ck_resolve::ProjectModuleTable;
use ck_syntax::{DeclHead, SyntaxNode, child_nodes};

use crate::lift::{GenericParam, lift_type_ref};
use crate::{Ty, TypeVarId};

/// One function's lifted signature: parameter types in order, the return type,
/// and the generic-parameter binders allocated by this pass. A non-generic
/// `fn` carries an empty `type_params` list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FnSignature {
    pub params: Vec<Ty>,
    pub ret: Ty,
    /// One entry per generic-parameter binder visible in this signature, in
    /// declaration order — the enclosing `impl` head's binders first, then the
    /// fn's own. Each carries the binder's interned name, its
    /// [`crate::GenericParamKind`], and the binder's source span (the
    /// secondary-label target for **E0706**). The body walker instantiates a
    /// generic call by allocating one **fresh** `TypeVarId` per TYPE entry
    /// (renaming) and substituting into `params` / `ret` before
    /// argument-vs-parameter collection — see
    /// TY3's binding collection.
    /// A VALUE entry (`n: Size`) has no variable to rename; it is here because a
    /// signature that spells it must not read it as free.
    pub type_params: Vec<crate::lift::GenericParam>,
    /// The fn's `where`-clause predicates (`TY4b`), each constraining one of
    /// `type_params` to a trait / concrete-type bound. Empty for a fn with no
    /// `where`-clause. The per-call check evaluates the **callee's** list at
    /// each generic call; the **caller's** list is the hypothesis set a generic
    /// body's inner call discharges against
    /// (`docs/impl/type-system/TY4-constraints-and-coherence.md#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body`).
    pub predicates: Vec<crate::predicate::Predicate>,
    /// One [`crate::GenericParamKind::Param`] binder per parameter, in order:
    /// the scope a later parameter, the return type and the body read a bound
    /// from (`docs/05-control.md`, "A type may name an earlier parameter").
    pub param_binders: Vec<crate::lift::GenericParam>,
}

impl FnSignature {
    /// Every bound the parameter and return types read off a parameter
    /// ([`crate::ParamBound`]), sorted and deduplicated. Non-empty exactly
    /// when the `fn` is a template stamped per call.
    #[must_use]
    pub fn named_bounds(&self) -> Vec<crate::ParamBound> {
        let mut out = Vec::new();
        for ty in self.params.iter().chain([&self.ret]) {
            crate::param_bound::collect_param_bounds(ty, &mut out);
        }
        out.sort();
        out.dedup();
        out
    }

    /// Just the [`TypeVarId`]s of `type_params`, in declaration order — the
    /// shape `Instantiation::new` reads. A **value** binder (`n: Size`) has no
    /// type variable and contributes nothing: it awaits a literal at
    /// monomorphisation, not a unification.
    #[must_use]
    pub fn type_param_vars(&self) -> Vec<TypeVarId> {
        self.type_params
            .iter()
            .filter_map(GenericParam::var)
            .collect()
    }
}

/// The project-global signature cache. Read-only after [`lift_signatures`]
/// returns; the body walker only ever looks up.
#[derive(Default, Debug)]
pub struct SignatureTable {
    fns: HashMap<FnId, FnSignature>,
    /// Each module `const`'s **declared** type, lifted from its ascription by
    /// the same [`lift_type_ref`] a parameter goes through. A `const`
    /// declaration is manifest (`docs/syntax.md`: every type visible), so the
    /// reference's type is the declaration's — read by the body walker's
    /// `Item(ItemRef::Const(_))` arm exactly as a fn reference reads
    /// [`Self::fn_signature`].
    consts: HashMap<ConstId, Ty>,
    /// Each effect operation's declared signature, lifted from the `effect`
    /// body by the law a `fn`'s is. A call names the effect, never the
    /// provider (`docs/10-effects.md`), so this is the type a call's result
    /// has, whichever provider services it.
    ops: HashMap<OpId, FnSignature>,
    /// The first [`TypeVarId`] not allocated by [`lift_signatures`]. The body
    /// walker forks its per-call instantiation counter from this value so
    /// fresh instantiation `Var`s do not collide with the ones in any
    /// signature. Read-only after the lift returns.
    next_var: u32,
}

impl SignatureTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The signature lifted for `id`, if any. Absence is intentional — a
    /// declaration whose signature TY2 could not lift reads as if its callee
    /// type were [`Ty::Unknown`], so the call types vacuously.
    #[must_use]
    pub fn fn_signature(&self, id: FnId) -> Option<&FnSignature> {
        self.fns.get(&id)
    }

    /// The declared signature of the effect operation `id`, if its
    /// declaration lifted.
    #[must_use]
    pub fn op_signature(&self, id: OpId) -> Option<&FnSignature> {
        self.ops.get(&id)
    }

    /// The declared type lifted for the module `const` `id`, if the
    /// declaration carried a readable ascription. Absence reads as
    /// [`Ty::Unknown`] at the reference — the fail-soft sentinel a missing fn
    /// signature already uses.
    #[must_use]
    pub fn const_type(&self, id: ConstId) -> Option<&Ty> {
        self.consts.get(&id)
    }

    /// The first [`TypeVarId`] index not allocated by the signature pass. The
    /// body walker uses this as the seed for its per-call instantiation
    /// counter — guaranteeing fresh `Var`s never alias a signature's.
    #[must_use]
    pub fn next_var(&self) -> u32 {
        self.next_var
    }

    /// Number of fn signatures cached.
    #[must_use]
    pub fn len(&self) -> usize {
        self.fns.len()
    }

    /// Whether the cache holds no signatures.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fns.is_empty()
    }
}

/// One parsed module page handed to the signature lift: its parse tree, its
/// source text, and the module-id the linker assigned it. A module spanning a
/// header + impl pair yields two `ParsedModule` entries with the same
/// `module` field — `lift_signatures` deduplicates per-`FnId`.
#[derive(Clone, Copy)]
pub struct ParsedModule<'a> {
    pub tree: &'a SyntaxNode,
    pub src: &'a str,
    pub module: ck_hir::ModuleId,
}

/// Walk every page's top-level declarations and lift each [`FnId`]'s signature.
/// The first encounter of a given `FnId` wins (the header-impl merge in
/// `ck_resolve` already verified the two declarations agree, slice N5).
///
/// The shared `next_var` counter is threaded through every signature lift so
/// `TypeVarId`s allocated for distinct fns never collide. The body walker
/// re-uses the same counter via the [`TypeVarAllocator`] in `check.rs` when it
/// instantiates a call, so instantiation `Var`s never collide with signature
/// `Var`s.
#[must_use]
pub fn lift_signatures<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> SignatureTable {
    let mut table = SignatureTable::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        // Every function the page declares — top-level, `test fn` inner fn and
        // `impl` method alike — already paired with its `FnId`. Each lifts its
        // own declared parameter / return / `where` types identically; nothing
        // here asks where a function was written.
        //
        // A `trait`'s methods are bodyless signatures the TY4a coherence pass
        // reads off the trait itself.
        for f in ck_resolve::module_fns(page.tree, page.src, scope, interner) {
            lift_fn_signature_for(&f, page.src, scope, interner, &mut table);
        }
        // Every module `const`'s declared ascription, lifted by the same law a
        // parameter's is: a reference to the const then synthesizes that type
        // instead of `Unknown`, so an operator ON a const ref selects its impl
        // exactly as one on a literal does.
        lift_page_const_types(page, scope, interner, &mut table);
        lift_page_op_signatures(page, scope, interner, &mut table);
    }
    table
}

/// Lift one page's `const` declarations into `table.consts`. Nothing here asks
/// what the initializer says — Law 4's declared side is the ascription, and the
/// driver's fold (`ck_driver::compile::const_fold`) admits the value against
/// that same declaration.
fn lift_page_const_types(
    page: ParsedModule<'_>,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SignatureTable,
) {
    for node in child_nodes(page.tree) {
        let Some(DeclHead::Const(c)) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(tok) = c.name() else { continue };
        let sym = interner.intern(tok.text(page.src));
        let Some(ItemRef::Const(id)) = scope.lookup(sym).map(|e| e.item) else {
            continue;
        };
        // First encounter wins, as the fn half does (a header + impl pair
        // declares the same `const` twice and N5 verified the two agree).
        if table.consts.contains_key(&id) {
            continue;
        }
        let Some(ty_ref) = c.ty() else { continue };
        let ty = crate::lift::lift_required_type_ref(ty_ref, page.src, scope, interner, &[]);
        table.consts.insert(id, ty);
    }
}

/// Lift one function's signature into `table` under the [`FnId`] that
/// identifies it. Where the function was declared is not a question this asks —
/// [`ck_resolve::module_fns`] settled identity; a top-level fn and an `impl`
/// method lift their declared parameter / return / `where` types identically
/// from here. What it DOES read off the function is its enclosing binder scope:
/// an `impl` head binds names its methods' signatures then spell, so those
/// binders are collected ahead of the method's own.
fn lift_fn_signature_for(
    f: &ck_resolve::ModuleFn<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SignatureTable,
) {
    let (id, fn_decl) = (f.id, f.decl);
    if table.fns.contains_key(&id) {
        // First encounter wins (header → impl is the usual order); N5 verified
        // the two would lift to the same `Ty` either way.
        return;
    }

    // Every binder VISIBLE here, outermost scope first: the enclosing `impl`
    // head's (which binds `n` in `impl Collection<List<Int, n>, Int>`), then the
    // fn's own `<…>` list. A bare binder draws a `TypeVarId` so a parameter or
    // return type naming it resolves to `Ty::Var`; an annotated one (`n: Size`)
    // binds a VALUE and draws none — it has no number until monomorphisation
    // substitutes a literal, which is precisely why it must not become a type
    // variable.
    let mut next_var = table.next_var;
    let binders: Vec<GenericParam> = f.enclosing_impl.map_or_else(Vec::new, |i| {
        crate::lift::decl_binders(i.node(), src, scope, interner, &mut next_var)
    });
    table.next_var = next_var;
    let sig = lift_decl_signature(fn_decl, binders, src, scope, interner, table);
    table.fns.insert(id, sig);
}

/// Lift every effect operation `page` declares into `table.ops`, under each
/// [`ck_hir::OpId`] the effect pass allocated for it. An operation is a `fn`
/// signature with no body (`ck_syntax::EffectOp::signature`), so it lifts by
/// the one law a free `fn`'s does: its parameters bind the later ones and the
/// return type, which is how `fn read(path: String<64>, bytes: Size) ->
/// List<byte, bytes>` names its bound (`docs/05-control.md`).
fn lift_page_op_signatures(
    page: ParsedModule<'_>,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SignatureTable,
) {
    for node in child_nodes(page.tree) {
        let Some(decl) = ck_syntax::EffectDecl::from_node(node) else {
            continue;
        };
        for op in decl.operations() {
            let Some(name) = op.name() else { continue };
            let ids: Vec<ck_hir::OpId> = interner.ops_named_at(name.span).collect();
            if ids.is_empty() || ids.iter().all(|id| table.ops.contains_key(id)) {
                continue;
            }
            let sig =
                lift_decl_signature(op.signature(), Vec::new(), page.src, scope, interner, table);
            for id in ids {
                table.ops.entry(id).or_insert_with(|| sig.clone());
            }
        }
    }
}

/// The one signature law, over a declaration's CST, for a free `fn`, a method
/// and an effect operation alike: `binders` is the scope enclosing the
/// declaration (an `impl` head's), and each parameter binds its name for the
/// later ones and the return type.
fn lift_decl_signature(
    fn_decl: ck_syntax::FnDecl<'_>,
    mut binders: Vec<GenericParam>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SignatureTable,
) -> FnSignature {
    let mut next_var = table.next_var;
    // A fn's own value binder is refused where it is declared (E0768,
    // `param_bound`), so it binds nothing here: its uses lift as the unbound
    // names they are, and the refusal stays that cause's one diagnostic.
    binders.extend(
        crate::lift::binder_list(fn_decl.generic_params(), src, interner, &mut next_var)
            .into_iter()
            .filter(|b| !b.is_value()),
    );
    table.next_var = next_var;

    // A parameter is in scope for every parameter after it and for the return
    // type, never for itself or an earlier one: the lift of parameter `i` sees
    // the binders of `0..i`. `param_args` refuses a later name (E0766).
    let mut param_binders: Vec<GenericParam> = Vec::new();
    let mut params: Vec<Ty> = Vec::new();
    for (index, p) in fn_decl.params().enumerate() {
        let scope_here = [binders.as_slice(), &param_binders].concat();
        params.push(lift_type_ref(p.ty(), src, scope, interner, &scope_here));
        if let Some(name) = p.name() {
            let sym = interner.intern(name.text(src));
            param_binders.push(GenericParam::param(sym, index, name.span));
        }
    }
    let scope_after = [binders.as_slice(), &param_binders].concat();
    let mut ret = lift_type_ref(fn_decl.return_type(), src, scope, interner, &scope_after);
    crate::param_bound::settle_signature(&mut params, &mut ret);
    // TY4b: lift the `where`-clause predicates against the fn's own binders, so
    // each constrained side resolves to a canonical `Ty::Var`.
    let predicates =
        crate::predicate::lift_where_predicates(fn_decl, src, scope, interner, &binders);
    FnSignature {
        params,
        ret,
        type_params: binders,
        predicates,
        param_binders,
    }
}
