//! User-function discovery — the S1 slice's driver half.
//!
//! Codegen can emit a user-defined `fn` call ([`ck_codegen::UserFn`]), but
//! something must first *find* the functions an entry body reaches and lower each
//! to Floor IR with its manifest parameter types. That is this module's job:
//! starting from the entry body (an actor's `spawn` or a `fn main`), it walks the
//! **transitive** set of non-intrinsic `fn` callees, lowers each, and reads its
//! parameter types off the lifted signature (manifest typing — never inferred).
//!
//! Since LC6 the walk is **instantiation-aware**: a generic `fn` is a closed
//! template, so the worklist carries `(fn × concrete type-args)` **stamps**
//! ([`crate::compile::mono`]) beside the plain monomorphic callees. Each stamp
//! lowers the template's one HIR body with its type arguments substituted
//! throughout (signature and `TypeckResults` alike — deterministic template
//! stamping, plan.md §5) and is emitted under its minted [`FnId`]. A generic
//! template reaching the walk *as itself* (an uninstantiated path — the actor /
//! mock entry bodies thread no stamps yet; the `fn main` AND `test fn` paths
//! now do) is a real error, never a polymorphic emission.
//!
//! Scope: callees are resolved within the entry's own module (the fixture's
//! `emit` lives beside `Main`). A cross-module or non-`Unit`-returning callee is
//! out of this slice's frame — the former is left unlowered (codegen then rejects
//! the call), the latter is an explicit error. Recursion bounds (E0901) belong to
//! a later slice and are not checked here.

use std::collections::{HashMap, HashSet};

use ck_codegen::IntrinsicTargets;
use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_load::LoadedFile;
use ck_lower::floor_ir::{self, ExprKind, Resolution};
use ck_resolve::{ResolvedModule, lower_body};
use ck_syntax::{DeclHead, FnDecl, SyntaxNode, child_nodes};
use ck_types::{Ty, TypeVarId};

use crate::compile::mono::{MonoTable, PendingStamp, stamps_for_body};
use crate::compile::{CompileError, Tables};

/// One user function discovered as a (transitive) callee of the entry body,
/// lowered to Floor IR and paired with its manifest parameter types. Owns its
/// Floor IR body; the codegen [`ck_codegen::UserFn`] borrows from it.
pub(crate) struct LoweredUserFn<'a> {
    /// The resolved handle of the function declaration.
    pub fn_id: FnId,
    /// The lowered Floor IR of the function's body block.
    pub body: floor_ir::Body,
    /// The parameter types, in declaration order (read off the signature).
    pub params: Vec<Ty>,
    /// The return type (read off the signature). `Ty::Unit` for the pre-FS4
    /// void callees; a value type (`Int`, a floor newtype handle) for a
    /// value-returning callee (FS4's `roundtrip -> Int`).
    pub ret: Ty,
    /// The source text this fn's body spans index into. Threaded per-fn (not
    /// shared across a whole module) so a callee lowered from a *different* file
    /// than the entry — an effect's bundled mock op (E2) — still recovers its
    /// literal values from the correct source.
    pub src: &'a str,
    /// The [`LocalId`] the first parameter binds to (E5). `0` for an ordinary
    /// callee; a bundled mock op fn is resolved with the effect's `test { }`
    /// items bound as an outer frame first, so its parameters start above them.
    pub param_base: u32,
    /// The frame this fn **declares** — `ck_types::frame_layout` over
    /// `TypeckResults::frame_slots` for the very results this body lowered
    /// with, so the frame the compiler declares and the frame the backend emits
    /// are two measurements of ONE activation (`plan_call_stack.md` §2.4
    /// option (i)).
    ///
    /// The LAYOUT, not the slots: it is laid out once, here, where the slots
    /// exist, and `compile::frames::FrameReport::join` reads it. Keeping the
    /// raw slots would leave the fold to be re-run at join time — one law, two
    /// folds, which is the shape every size divergence in this compiler has
    /// had.
    pub declared_frame: ck_types::FrameLayout,
    /// The fn's declared name, so a frame-reconciliation row names a function
    /// rather than an id.
    pub label: String,
}

/// The inputs the walk needs beyond the entry body: the entry module's CST,
/// source, scope, and already-resolved bodies (callee bodies are reused from
/// here, not re-resolved), the intrinsic table (to tell a floor leaf from a user
/// callee), and the project-global type tables (manifest parameter types off the
/// signature table + the LC1 per-body `TypeckResults` re-check). Grouped so
/// [`collect_user_fns`] keeps a readable parameter list.
pub(crate) struct DiscoveryCx<'src, 'a> {
    pub tree: &'a SyntaxNode,
    /// The entry file's source. Carries its own lifetime (`'src`) because each
    /// [`LoweredUserFn`] borrows it for the whole compile, outliving the
    /// short-lived borrows (`tables`, `resolved`) of the discovery walk.
    pub src: &'src str,
    pub scope: &'a ModuleScope,
    pub resolved: &'a ResolvedModule,
    pub intrinsics: &'a IntrinsicTargets,
    pub tables: &'a Tables,
    /// The FS5-Arena alloc-retarget + `FS7a` supervisor special-form facts every
    /// discovered body lowers with — armed on the freestanding paths, inert on
    /// a pre-armed probe (codegen rejects an unarmed allocation honestly, FS8).
    pub seam: crate::compile::SeamFacts,
    /// The T4 module-const fold — a const reference in a discovered body
    /// lowers to its settled immediate (`lower_const_ref`).
    pub consts: &'a ck_lower::ConstFacts,
    /// The closure-global may-raise fn set (LC10, cross-module since `MA3a`) —
    /// unioned into the per-walk raise facts so a discovered body's call to
    /// another module's raising fn gets its post-call cell check.
    pub may_raise: &'a HashSet<FnId>,
    /// The entry file — the §2a-generated region seats (`compile::seat_facts_for`)
    /// read off it per discovered body.
    pub file: &'a ck_load::LoadedFile,
}

/// Discover + lower the transitive user-fn callees the `fn main` body `floor`
/// reaches in `f`'s module (S1, the `ckc run <dir>` fn-main path): build the
/// discovery context over the project-global type tables and walk the callee set
/// via [`collect_user_fns`]. `mono` / `pending` carry the LC6 stamp registry and
/// the instantiations already enumerated over the entry body itself. A thin
/// wrapper the driver's `try_emit_fn_main` calls so it stays under the R4
/// function-LoC cap.
///
/// # Errors
/// [`CompileError::Monomorphize`] on the LC6 stamping failures propagated from
/// [`collect_user_fns`] (a generic template reached without an instantiation,
/// an un-enumerable stamp).
#[allow(clippy::too_many_arguments)] // the thin DiscoveryCx-building wrapper: the six context inputs it bundles into the cx, the entry floor, the interner, and the LC6 (registry, pending-stamps) pair.
pub(crate) fn discover_main_user_fns<'a>(
    f: &'a LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    intrinsics: &IntrinsicTargets,
    tables: &Tables,
    floor: &floor_ir::Body,
    interner: &mut Interner,
    stamping: (&mut MonoTable, Vec<PendingStamp>),
    seam: crate::compile::SeamFacts,
    consts: &'a ck_lower::ConstFacts,
    may_raise: &'a HashSet<FnId>,
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let (mono, pending) = stamping;
    let cx = DiscoveryCx {
        tree: &f.tree,
        src: &f.src,
        scope,
        resolved,
        intrinsics,
        tables,
        seam,
        consts,
        may_raise,
        file: f,
    };
    collect_user_fns(floor, &cx, interner, mono, pending)
}

/// One discovery work item: a plain monomorphic callee, or an LC6 stamp (a
/// generic template × one concrete instantiation, emitted under its minted
/// [`FnId`]).
enum Work {
    Plain(FnId),
    Stamp(PendingStamp),
}

/// Walk the transitive non-intrinsic `fn` callees reachable from `entry_body`
/// (plus the entry's own `pending` LC6 stamps), lowering each to Floor IR
/// paired with its manifest parameter types — a stamp with its type arguments
/// substituted first.
///
/// # Errors
/// [`CompileError::Monomorphize`] if a generic template is reached without an
/// instantiation, or if a stamp cannot be enumerated ([`stamps_for_body`]'s
/// honesty errors). A callee's return type is no longer gated here — its
/// crossing shape (a record's flattened words included) is codegen's ABI
/// concern (FC-a).
pub(crate) fn collect_user_fns<'src>(
    entry_body: &floor_ir::Body,
    cx: &DiscoveryCx<'src, '_>,
    interner: &mut Interner,
    mono: &mut MonoTable,
    pending: Vec<PendingStamp>,
) -> Result<Vec<LoweredUserFn<'src>>, CompileError> {
    let decls = fn_decls_by_id(cx.tree, cx.src, cx.scope, interner);
    // LC10: one raise-fact table per module walk (inert when the whole
    // closure never raises) — each callee body lowers with the same
    // may-raise set, the closure-global one unioned in.
    let raise_facts = crate::compile::raise::build_raise_facts(
        interner,
        &cx.tables.field_types,
        cx.resolved,
        cx.may_raise,
    );
    // The shared value-type ABI table (FC-a records + FC-b mixed-union frames)
    // — the same builder `fn main` uses, so caller + callee agree on every frame.
    let record_layouts = crate::compile::record_abi::build_abi_layouts(interner, cx.tables);

    let mut visited: HashSet<FnId> = HashSet::new();
    let mut worklist: Vec<Work> = pending.into_iter().map(Work::Stamp).collect();
    worklist.extend(
        user_callees(entry_body, cx.intrinsics)
            .into_iter()
            .map(Work::Plain),
    );
    let mut out = Vec::new();

    while let Some(work) = worklist.pop() {
        let (fn_id, stamp) = match &work {
            Work::Plain(id) => (*id, None),
            Work::Stamp(s) => (s.orig, Some(s)),
        };
        let emitted_id = stamp.map_or(fn_id, |s| s.stamped);
        if visited.contains(&emitted_id) {
            continue;
        }
        let Some((fn_decl, body_idx, subst, params, ret)) =
            resolve_work(fn_id, stamp, &decls, cx, (interner, &*mono))?
        else {
            continue;
        };
        let Some(body_node) = fn_decl.body() else {
            continue;
        };
        // Mark visited only when actually lowering (a self-recursive callee
        // must not re-enqueue itself; the skip paths above stay unmarked —
        // see [`resolve_work`] on the stamped-`Ref` echo).
        visited.insert(emitted_id);

        let stamp_args = stamp.map(|s| s.args.clone());
        let (body, declared_frame) = lower_callee_body(
            (fn_decl, body_node, fn_id, body_idx),
            cx,
            interner,
            (mono, &mut worklist),
            stamp_args
                .as_ref()
                .map(|args| (subst.as_slice(), args.as_slice())),
            (&raise_facts, &record_layouts),
        )?;
        worklist.extend(
            user_callees(&body, cx.intrinsics)
                .into_iter()
                .map(Work::Plain),
        );
        out.push(LoweredUserFn {
            fn_id: emitted_id,
            body,
            params,
            ret,
            src: cx.src,
            param_base: 0,
            declared_frame,
            label: fn_label(
                fn_decl,
                cx.file,
                stamp_args.as_deref(),
                interner,
                emitted_id,
            ),
        });
    }

    Ok(out)
}

/// The parts one work item lowers with: the declaration, its resolved body
/// index, the LC6 substitution (empty for a plain monomorphic callee), and the
/// substituted parameter / return types. `Ok(None)` skips the item WITHOUT
/// marking it visited: a callee not declared in this module is cross-module —
/// out of frame for a plain callee, and a stamped copy's `Ref` shows up in
/// `user_callees` as a plain minted id too (never in `decls`); marking that
/// echo visited would swallow the real `Work::Stamp` item behind it.
///
/// LC6 cross-module (this slice): a stamp whose template lives in ANOTHER
/// module is also `Ok(None)` here — its stamped `FnId` rides the entry floor +
/// same-module bodies as an ordinary `Ref`, so the FS3 cross-module fixpoint
/// (`compile::cross_module`) picks it up off `user_callees` and lowers the
/// template body with its type arguments substituted, under the shared
/// [`MonoTable`]. Erroring here (as before this slice) would refuse an app that
/// pins a stdlib generic; skipping routes it to the path that CAN lower it.
///
/// # Errors
/// [`CompileError::Monomorphize`] for a generic template reached WITHOUT an
/// instantiation (a closed template never lowers as itself, plan.md §5 — the
/// entry paths that thread no stamps yet). A return type is not gated (FC-a —
/// its crossing shape is codegen's ABI concern).
/// What [`resolve_work`] hands back for one lowerable work item: the
/// declaration, its resolved body index, the LC6 substitution (empty for a
/// plain monomorphic callee), and the substituted parameter / return types.
type WorkParts<'t> = (FnDecl<'t>, usize, Vec<(TypeVarId, Ty)>, Vec<Ty>, Ty);

/// One stamp's lowering inputs: the canonical-`Var` → concrete substitution
/// and the concrete type-argument list (the cross-instantiation guard's key).
type StampSubst<'a> = (&'a [(TypeVarId, Ty)], &'a [Ty]);

fn resolve_work<'t>(
    fn_id: FnId,
    stamp: Option<&PendingStamp>,
    decls: &HashMap<FnId, FnDecl<'t>>,
    cx: &DiscoveryCx<'_, '_>,
    registry: (&Interner, &MonoTable),
) -> Result<Option<WorkParts<'t>>, CompileError> {
    let (interner, mono) = registry;
    let Some(fn_decl) = decls.get(&fn_id) else {
        // Cross-module (plain callee OR a stamp whose template lives in another
        // module): skip WITHOUT marking visited. A plain cross-module callee is
        // out of same-module frame; a cross-module stamp's stamped `FnId` rides
        // the lowered bodies as a `Ref` and the FS3 cross-module fixpoint lowers
        // it under the shared `MonoTable` (this slice). Not an error either way.
        let _ = stamp;
        return Ok(None);
    };
    let Some(&body_idx) = cx.resolved.bodies_by_fn.get(&fn_id) else {
        return Ok(None);
    };
    let Some(signature) = cx.tables.signatures.fn_signature(fn_id) else {
        return Ok(None);
    };
    let subst: Vec<(TypeVarId, Ty)> = match stamp {
        Some(s) => signature
            .type_param_vars()
            .into_iter()
            .zip(s.args.iter().cloned())
            .collect(),
        None if mono.is_bound_template(fn_id) => {
            let name = interner.resolve(interner.fn_data(fn_id).name).to_owned();
            return Err(CompileError::Monomorphize(
                crate::compile::MonoError::UnstampedTemplate(name),
            ));
        }
        None if signature.type_params.is_empty() => Vec::new(),
        None => {
            let name = interner.resolve(interner.fn_data(fn_id).name).to_owned();
            return Err(CompileError::Monomorphize(
                crate::compile::MonoError::NoInstantiation(name),
            ));
        }
    };
    let mut params: Vec<Ty> = signature
        .params
        .iter()
        .map(|p| ck_types::substitute_ty(p, &subst))
        .collect();
    // Ruling 3: a bound stamp's parameters are the argument types it was
    // minted for.
    if let Some(s) = stamp {
        for (i, ty) in mono.stamp_bounds(fn_id, &s.args, subst.len()) {
            if let Some(p) = params.get_mut(i) {
                *p = ty;
            }
        }
    }
    let ret = ck_types::substitute_ty(&signature.ret, &subst);
    // FC-a: a return type's crossing shape (`Unit` void, a scalar word, a
    // record's flattened word sequence, a union's tag/frame) is codegen's ABI
    // concern, read from the settled snapshots — no driver-side gate refuses a
    // multi-word return.
    Ok(Some((*fn_decl, body_idx, subst, params, ret)))
}

/// Lower one discovered callee's body to Floor IR — **typed** (LC1: its
/// `TypeckResults` re-checked against the project-global tables for this exact
/// HIR body) and with its variant facts built from the HIR *before* lowering
/// (LC2/LC5 — arm tags + the per-union mixed layouts the pass folds variant
/// arms and payload constructions through). Binder names are deliberately NOT
/// threaded (as before LC2): a record destructure inside a discovered callee
/// stays out of frame.
///
/// LC6: `stamp` carries a monomorphized copy's substitution + type arguments —
/// the checked results are substituted before the body's own generic call
/// sites are enumerated ([`stamps_for_body`], with the cross-instantiation
/// guard armed), so a same-instantiation self-call reuses this very stamp.
/// Newly minted stamps are queued onto `mono_wl`'s worklist.
fn lower_callee_body(
    decl: (FnDecl<'_>, &SyntaxNode, FnId, usize),
    cx: &DiscoveryCx<'_, '_>,
    interner: &mut Interner,
    mono_wl: (&mut MonoTable, &mut Vec<Work>),
    stamp: Option<StampSubst<'_>>,
    abi: (&ck_lower::RaiseFacts, &ck_lower::layout::RecordLayouts),
) -> Result<(floor_ir::Body, ck_types::FrameLayout), CompileError> {
    let (raise_facts, record_layouts) = abi;
    let (fn_decl, body_node, fn_id, body_idx) = decl;
    let (mono, worklist) = mono_wl;
    let hir = lower_body(body_node, &cx.resolved.bodies[body_idx], cx.src, interner);
    let types = crate::compile::typecheck::fn_body_types(
        fn_decl,
        &hir,
        &cx.resolved.bodies[body_idx],
        fn_id,
        cx.tables,
        cx.src,
        cx.scope,
        interner,
    );
    // LC6: a stamp lowers the template's one body with its type arguments
    // substituted throughout the checked results — deterministic template
    // stamping, never a re-check (plan.md §5).
    let types = match stamp {
        Some((subst, args)) => {
            let bounds = mono.stamp_bounds(fn_id, args, subst.len());
            crate::compile::mono::apply_bound_stamp(types.substituted(subst), &hir, &bounds)
        }
        None => types,
    };
    let mut new_pending = Vec::new();
    let stamps = stamps_for_body(
        &hir,
        &types,
        cx.intrinsics,
        interner,
        mono,
        &mut new_pending,
        stamp.map(|(_, args)| (fn_id, args)),
    )?;
    worklist.extend(new_pending.into_iter().map(Work::Stamp));
    let variant_facts = crate::compile::maps::build_variant_facts(
        cx.tree,
        cx.src,
        cx.scope,
        &hir,
        interner,
        &cx.tables.payload_types,
        &cx.tables.field_types,
    );
    // T-1b: a discovered callee (an impl method body included) may itself call
    // trait methods — settle those to their impl `FnId`s so they lower to direct
    // `Call`s the walk then discovers transitively.
    let method_impls =
        crate::compile::mono::method_impls_for_body(&hir, &types, interner, cx.tables);
    // The §2a pinned trait calls (`Actor::start::<T>()`) settle here too — a
    // same-module discovered body starts a child actor exactly as a
    // cross-module one does (`compile::mono::settle_pinned_trait_calls`).
    let mut stamps = stamps;
    let mut types = types;
    crate::compile::mono::settle_pinned_trait_calls(
        &hir,
        cx.tree,
        cx.src,
        cx.scope,
        cx.tables,
        interner,
        (&mut stamps, &mut types),
    );
    let seats = crate::compile::seat_resolve::seat_facts_for(
        cx.file,
        &cx.resolved.bodies[body_idx],
        cx.tables,
    );
    let declared_frame =
        crate::compile::frames::declared_frame(interner, cx.tables, &types.frame_slots());
    let body = ck_lower::lower_body_full(
        &hir,
        &types,
        cx.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        record_layouts,
        (interner.string_id(), interner.list_id()),
        &stamps,
        &method_impls,
        cx.consts,
        raise_facts,
        cx.seam.arena,
        cx.seam.loops,
        &seats,
        // The crash trail: the unit's capacity + this fn's DECLARATION span —
        // a span, never a name (ruling #46 (3): no strings in the binary).
        ck_lower::TrailFacts::for_body(cx.seam.trail_capacity, fn_decl.name().map(|n| n.span)),
    )
    .map_err(CompileError::Lowering)?;
    Ok((body, declared_frame))
}

/// How a frame-reconciliation row names a function: its **page-qualified**
/// label, `<Page>::[<Trait>@<Type>::]<name>[<A, B>]` — the key
/// `tests/frame_pin/*.pin` stores rows under. Every part is a source fact: the
/// page the declaration lives on, the `(Trait, Type)` coherence key of the
/// `impl` block when it is a method (two same-named methods on one page are two
/// different functions), the declared name, and — for an LC6 stamp — the
/// concrete type arguments that make one template's copies distinct
/// activations. **No [`FnId`] enters**, so adding an unrelated stdlib page
/// moves no pin.
///
/// The `ck_user_fn_<id>` form is the one exception, for a nameless declaration
/// (already diagnosed upstream — a row with no name is still a row that must
/// not go missing). No corpus pin holds one.
pub(crate) fn fn_label(
    decl: FnDecl<'_>,
    f: &LoadedFile,
    stamp_args: Option<&[Ty]>,
    interner: &Interner,
    id: FnId,
) -> String {
    let page = f.module_name().unwrap_or("?");
    let Some(name) = decl.name() else {
        return format!("{page}::ck_user_fn_{}", id.0);
    };
    format!(
        "{page}::{}{}{}",
        impl_prefix(&f.tree, &f.src, name.span),
        name.text(&f.src),
        stamp_suffix(stamp_args, interner)
    )
}

/// The `Trait@Type::` infix a method's label carries: the `(Trait, Type)`
/// coherence key of the `impl` block declaring the method whose name spans
/// `name`. Unique on the page by the strict-orphan rule, and unmoved when the
/// page's declarations are reordered. Empty for a top-level `fn`.
fn impl_prefix(tree: &SyntaxNode, src: &str, name: ck_span::Span) -> String {
    child_nodes(tree)
        .filter_map(|n| match DeclHead::from_node(n) {
            Some(DeclHead::Impl(i)) => Some(i),
            _ => None,
        })
        .find(|i| {
            i.methods()
                .any(|m| m.name().is_some_and(|n| n.span == name))
        })
        .map_or_else(String::new, |i| {
            let head = |t: Option<ck_syntax::NameToken>| t.map_or("?", |n| n.text(src));
            format!("{}@{}::", head(i.trait_name()), head(i.self_type_name()))
        })
}

/// The `<A, B>` suffix an LC6 stamp's label carries — the concrete type
/// arguments its copy was minted for, in the template's declaration order.
/// Empty for a plain monomorphic fn: `Prelude::sizeof<usize>` and
/// `Prelude::sizeof<Int>` are two activations with two frames, and one label
/// cannot name both.
fn stamp_suffix(args: Option<&[Ty]>, interner: &Interner) -> String {
    match args {
        Some(args) if !args.is_empty() => {
            let rendered: Vec<String> = args
                .iter()
                .map(|t| ck_types::display(t, interner).to_string())
                .collect();
            format!("<{}>", rendered.join(", "))
        }
        _ => String::new(),
    }
}

/// The non-intrinsic `fn` callees a body references: every `Ref` to an
/// [`ItemRef::Fn`] that is **not** a registered floor intrinsic. Interface ops
/// (`Resolution::Op`) and intrinsic leaves are excluded — they are not user fns.
/// `pub(crate)` so the driver's cross-module provider lowering (FS3) can walk a
/// dispatched provider fn's transitive `Item(Fn)` callees the same way.
pub(crate) fn user_callees(body: &floor_ir::Body, intrinsics: &IntrinsicTargets) -> Vec<FnId> {
    body.iter()
        .filter_map(|e| match e.kind {
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(id))) if !intrinsics.contains(id) => {
                Some(id)
            }
            _ => None,
        })
        .collect()
}

/// Map every top-level `fn` in `tree` to its declaration, keyed by the [`FnId`]
/// its name resolves to in `scope`. Mirrors `ck_resolve`'s per-decl `FnId`
/// lookup; a nameless or non-`Fn`-resolving decl is skipped. `pub(crate)` so the
/// driver's cross-module provider lowering (FS3) can locate a dispatched provider
/// fn's declaration by its `FnId` in any closure module.
pub(crate) fn fn_decls_by_id<'a>(
    tree: &'a SyntaxNode,
    src: &'a str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> HashMap<FnId, FnDecl<'a>> {
    let mut map = HashMap::new();
    for node in child_nodes(tree) {
        match DeclHead::from_node(node) {
            Some(DeclHead::Fn(f)) => {
                let Some(name) = f.name() else {
                    continue;
                };
                let sym = interner.intern(name.text(src));
                if let Some(ItemRef::Fn(fn_id)) = scope.lookup(sym).map(|e| e.item) {
                    map.insert(fn_id, f);
                }
            }
            // T-1b: impl methods are anonymous (no scope entry) but DO join the
            // discovery spine — a resolved method call lowers to a `Ref` to the
            // method's minted `FnId`, which `user_callees` finds. Map each impl
            // method's `FnId` (looked up by its name span, the N1-minted handle)
            // to its `FnDecl` so `resolve_work` locates + lowers it, rather than
            // silently missing it (the runbook's breakage point).
            Some(DeclHead::Impl(impl_decl)) => {
                for method in impl_decl.methods() {
                    let Some(name) = method.name() else { continue };
                    if let Some(fn_id) = interner.impl_method_fn(name.span) {
                        map.insert(fn_id, method);
                    }
                }
            }
            _ => {}
        }
    }
    map
}
