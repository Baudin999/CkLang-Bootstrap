//! The **FS3 cross-module lowering fixpoint**, split out of
//! [`super::fn_main`] (R3, the file-LoC cap — `MA3a`'s closure-global raise
//! facts tipped it): lower an arbitrary cross-module target set as codegen
//! user fns. Every entry path rides it — the dispatched CkLang providers
//! (FS3), the arena unit (FS5-Arena), the supervisor/test floors
//! (`FS7a`/FS-test), and any direct cross-module callee (FS6's
//! `Meta::crashed`, `MA3a`'s `Mailbox::*`).

use ck_codegen::{IntrinsicTargets, MemTypes};
use ck_hir::{FnId, Interner, ModuleScope};
use ck_load::LoadedFile;
use ck_load::LoadedProject;
use ck_resolve::{lower_body, resolve_module_bodies};
use ck_types::{Ty, TypeVarId};

use crate::user_fns::LoweredUserFn;

use super::fn_main::collect_mem_types;
use super::mono::{MonoTable, stamps_for_body};
use super::{ClosureAnalysis, CompileError, SeamFacts, Tables, typecheck};

/// Lower an arbitrary cross-module target set as codegen user fns — the FS3
/// provider fixpoint, generalized so FS5-Arena's `Arena::{alloc, install}`
/// lower through the SAME machinery: locate each target `FnId`'s declaration
/// in whatever closure module holds it, resolve that module's bodies, lower
/// the body, and queue its transitive `Item(Fn)` callees (a bounded fixpoint
/// over `done`). Each module's `Memory` turbofish widths merge into
/// `mem_types` (the FS4 map is span-keyed, so per-module entries compose).
///
/// **Reproducibility (R-det): every set here is a `BTreeSet`, never a
/// `HashSet`.** The order this fixpoint pushes into `out` IS the order codegen
/// declares and defines `ck_user_fn_<id>` symbols in, so it fixes every function
/// address, every `.Ldata` rodata index and the final alignment pad — i.e. the
/// emitted ELF's bytes. A `HashSet<FnId>` iterates in an order that depends on
/// `RandomState`'s per-process seed, so the same compiler on the same input
/// emitted a *different* (semantically equal) binary on every run. Ordering by
/// `FnId` makes the sweep explicit and stable. This does not change WHICH fns
/// are lowered — `targets`/`done` are sets either way — only the sequence in
/// which equal work happens.
#[allow(clippy::too_many_arguments)] // the FS3 fixpoint's inputs grew the (seam facts, mem-type sink) pair + the shared LC6 mono registry; the accumulators already ride a tuple.
pub(super) fn lower_cross_module_fns<'a>(
    mut targets: std::collections::BTreeSet<FnId>,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    seam: SeamFacts,
    mem_types: &mut MemTypes,
    mono: &mut MonoTable,
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let mut done: std::collections::BTreeSet<FnId> = std::collections::BTreeSet::new();
    let mut out: Vec<LoweredUserFn<'a>> = Vec::new();

    // B (FC-a cross-module): the SAME shared value-type ABI table `fn main` and
    // its same-module callees lower under (`user_fns.rs` `build_abi_layouts`),
    // built once here where `interner` + `tables` are in hand and threaded into
    // every provider body — so a stdlib- or foreign-module record crosses the
    // boundary + projects by the same layout the caller uses, never an empty one.
    let record_layouts = crate::compile::record_abi::build_abi_layouts(interner, tables);

    // One cache slot per closure module file, parallel to `module_files()`. The
    // fixpoint sweeps every file on every round, but a module's facts — its
    // `FnId → FnDecl` map, its resolved bodies, its raise facts — are the same on
    // round 15 as on round 1 (their inputs are the immutable CST, the linked
    // module table and the closure-global effect / may-raise sets; only the
    // interner mutates, and interning is idempotent). Without the cache a 56-file
    // closure re-derives all of it 15 times over — ~80% of the fixpoint's cost.
    let mut cache: Vec<Option<ModuleFacts<'a>>> = loaded.module_files().map(|_| None).collect();

    while !targets.is_empty() {
        let mut next: std::collections::BTreeSet<FnId> = std::collections::BTreeSet::new();
        for (f, slot) in loaded.module_files().zip(cache.iter_mut()) {
            lower_module_targets(
                f,
                &targets,
                analysis,
                tables,
                interner,
                (&mut done, &mut next, &mut out),
                seam,
                mem_types,
                &record_layouts,
                mono,
                slot,
            )?;
        }
        // Only carry forward callees not yet lowered; targets never found in any
        // module (a cross-dependency gap) drop out — guaranteeing termination.
        targets = next.into_iter().filter(|t| !done.contains(t)).collect();
    }
    Ok(out)
}

/// One closure module's fixpoint-invariant facts, memoized across rounds.
///
/// `decls` is derived as soon as the file is first swept (it is what decides
/// whether the module holds any target at all). `resolved` is filled **lazily**,
/// the first round the module actually holds one — a closure module that never
/// contributes a body must never pay a resolution.
struct ModuleFacts<'a> {
    /// The linked module this file declares.
    module_id: ck_hir::ModuleId,
    /// Its top-level fns and impl methods by `FnId` (the target membership test).
    decls: std::collections::HashMap<FnId, ck_syntax::FnDecl<'a>>,
    /// Its resolved bodies paired with its LC10 raise facts, once needed.
    resolved: Option<(ck_resolve::ResolvedModule, ck_lower::RaiseFacts)>,
}

/// Derive one closure file's [`ModuleFacts`] — `None` when the file names no
/// linked module (a manifest-only or unlinked page), which makes it permanently
/// uninteresting to the fixpoint.
fn build_module_facts<'a>(
    f: &'a LoadedFile,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Option<ModuleFacts<'a>> {
    let module_id = f
        .module_name()
        .and_then(|m| analysis.linked.modules.module(interner.intern(m)))?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let decls = crate::user_fns::fn_decls_by_id(&f.tree, &f.src, scope, interner);
    Some(ModuleFacts {
        module_id,
        decls,
        resolved: None,
    })
}

/// Lower the subset of `targets` declared in one closure module `f`: resolve the
/// module's bodies once (memoized in `slot` for every later round), then lower
/// each target fn's body **typed** (LC1 — its `TypeckResults` re-checked against
/// the project-global `tables`; a stdlib provider body's diagnostics reconcile
/// against the stdlib's own `trap.md`, so the re-check surfaces nothing new),
/// recording it into `out`, marking it `done`, and queuing its `Item(Fn)`
/// callees in `next`. A module holding none of the targets is a cheap early
/// return. `acc` is `(done, next, out)` — the fixpoint's shared accumulators;
/// `slot` is this file's [`ModuleFacts`] cache slot.
#[allow(clippy::too_many_arguments)] // the FS3 per-module fixpoint step grew the (seam facts, mem-type sink) pair, the shared LC6 mono registry + the per-file memo slot; the accumulators already ride a tuple.
fn lower_module_targets<'a>(
    f: &'a LoadedFile,
    targets: &std::collections::BTreeSet<FnId>,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    acc: (
        &mut std::collections::BTreeSet<FnId>,
        &mut std::collections::BTreeSet<FnId>,
        &mut Vec<LoweredUserFn<'a>>,
    ),
    seam: SeamFacts,
    mem_types: &mut MemTypes,
    record_layouts: &ck_lower::layout::RecordLayouts,
    mono: &mut MonoTable,
    slot: &mut Option<ModuleFacts<'a>>,
) -> Result<(), CompileError> {
    let (done, next, out) = acc;
    if slot.is_none() {
        *slot = build_module_facts(f, analysis, interner);
    }
    let Some(facts) = slot.as_mut() else {
        return Ok(());
    };
    let Some(scope) = analysis.linked.modules.scope(facts.module_id) else {
        return Ok(());
    };
    let here = targets_here(targets, &facts.decls, mono);
    if here.is_empty() {
        return Ok(());
    }
    if facts.resolved.is_none() {
        let resolved = resolve_module_bodies(
            &f.tree,
            &f.src,
            scope,
            &analysis.linked.modules,
            &analysis.effects,
            interner,
        );
        // LC10: this module's raise facts, closed over the closure-global
        // may-raise set (a floor unit may call another module's raising fn).
        let raise_facts = super::raise::build_raise_facts(
            interner,
            &tables.field_types,
            &resolved,
            &analysis.may_raise,
        );
        facts.resolved = Some((resolved, raise_facts));
    }
    let Some((resolved, raise_facts)) = facts.resolved.as_ref() else {
        return Ok(());
    };
    let decls = &facts.decls;
    for t in here {
        // `done` is marked only after a successful lowering (below) so a bodiless
        // `.ckh` header decl skips unmarked and its `.ck` impl body still lowers.
        if done.contains(&t) {
            continue;
        }
        let ctx: LowerHere<'_, '_> = (
            f,
            resolved,
            tables,
            scope,
            (raise_facts, seam, &analysis.consts),
            record_layouts,
            (&mut *mono, &analysis.intrinsics),
        );
        let Some(lowered) = lower_provider_here(ctx, decls, t, interner)? else {
            continue;
        };
        done.insert(t);
        record_lowered_target(
            lowered,
            (f, scope, &tables.field_types, &tables.payload_types),
            analysis,
            interner,
            (done, next, out),
            mem_types,
        )?;
    }
    Ok(())
}

/// The shared lowering context one fixpoint-step target lowers under: the file
/// (whose `'a` source the [`LoweredUserFn`] borrows), the module's resolved
/// bodies + scope, the project tables, the (raise facts, seam) pair, the shared
/// value-type layouts, and the (LC6 mono registry, intrinsics) pair. Bundled so
/// [`lower_module_targets`]' loop stays one `if` over a shared epilogue.
type LowerHere<'a, 'r> = (
    &'a LoadedFile,
    &'r ck_resolve::ResolvedModule,
    &'r Tables,
    &'r ModuleScope,
    (
        &'r ck_lower::RaiseFacts,
        SeamFacts,
        &'r ck_lower::ConstFacts,
    ),
    &'r ck_lower::layout::RecordLayouts,
    (&'r mut MonoTable, &'r IntrinsicTargets),
);

/// Lower one ordinary `FnDecl` provider target (`lower_module_targets`' non-
/// receive arm): resolve its template `orig` (a stamp's minted id maps back to
/// the declaration it copies), locate the body + declaration, and lower it.
/// `Ok(None)` for a target this module does not actually declare a body for.
fn lower_provider_here<'a>(
    ctx: LowerHere<'a, '_>,
    decls: &std::collections::HashMap<FnId, ck_syntax::FnDecl<'_>>,
    t: FnId,
    interner: &mut Interner,
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
    let (f, resolved, tables, scope, facts, record_layouts, mono) = ctx;
    let orig = mono.0.stamp_origin(t).map_or(t, |(o, _)| o);
    let Some(&idx) = resolved.bodies_by_fn.get(&orig) else {
        return Ok(None);
    };
    let Some(fn_decl) = decls.get(&orig).copied() else {
        return Ok(None);
    };
    lower_provider_fn(
        f,
        fn_decl,
        (t, orig),
        &resolved.bodies[idx],
        tables,
        scope,
        interner,
        facts,
        record_layouts,
        mono,
    )
}

/// The subset of `targets` this module's `decls` actually declares, **ascending
/// by `FnId`** — `targets` is a `BTreeSet`, so this `Vec` (which is the order the
/// module's bodies are lowered and therefore emitted in) is reproducible across
/// processes. See [`lower_cross_module_fns`] on R-det.
///
/// LC6: a stamp target is held by the module that declares its TEMPLATE
/// (`orig`), never the minted id — resolve through `stamp_origin` before the
/// membership test so a stamped copy is routed to its template's module.
fn targets_here(
    targets: &std::collections::BTreeSet<FnId>,
    decls: &std::collections::HashMap<FnId, ck_syntax::FnDecl<'_>>,
    mono: &MonoTable,
) -> Vec<FnId> {
    targets
        .iter()
        .copied()
        .filter(|t| decls.contains_key(&mono.stamp_origin(*t).map_or(*t, |(o, _)| o)))
        .collect()
}

/// Record one lowered cross-module fn into the fixpoint's accumulators: merge
/// its module's FS4 `Memory` turbofish widths (read off ITS module CST), queue
/// its not-yet-lowered `Item(Fn)` callees, and keep the lowered body. `acc` is
/// the same `(done, next, out)` triple [`lower_module_targets`] threads.
fn record_lowered_target<'a>(
    lowered: LoweredUserFn<'a>,
    module: (
        &LoadedFile,
        &ModuleScope,
        &ck_types::FieldTypeTable,
        &ck_types::PayloadTypeTable,
    ),
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    acc: (
        &mut std::collections::BTreeSet<FnId>,
        &mut std::collections::BTreeSet<FnId>,
        &mut Vec<LoweredUserFn<'a>>,
    ),
    mem_types: &mut MemTypes,
) -> Result<(), CompileError> {
    let (f, scope, field_types, payload_types) = module;
    let (done, next, out) = acc;
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        // A cross-module target keys its widths under its emit `FnId` — a
        // monomorphized stamp's per-stamp width, disambiguating the template span
        // it shares with sibling monomorphizations.
        &[(Some(lowered.fn_id), &lowered.body)],
        interner,
        (field_types, &f.path),
        payload_types,
        mem_types,
    )?;
    for c in crate::user_fns::user_callees(&lowered.body, &analysis.intrinsics) {
        if !done.contains(&c) {
            next.insert(c);
        }
    }
    out.push(lowered);
    Ok(())
}

/// Lower one cross-module target fn's body to an owned [`LoweredUserFn`] —
/// **typed** (LC1: its `TypeckResults` re-checked against the project-global
/// `tables` for this exact HIR body; a stdlib body's diagnostics reconcile
/// against the stdlib's own `trap.md`, so the re-check surfaces nothing new).
/// `Ok(None)` for a bodiless decl (already diagnosed upstream). `ids` is the
/// `(emit id, template orig)` pair — equal for a plain fn; for a stamp the emit
/// id is the minted copy and `orig` the template read from. `facts` is the
/// (module raise facts, seam facts) pair — `Arena::alloc`'s OOM `Panic::raise`
/// desugars through the former (FS5-Arena), `Supervisor.ck`'s special forms
/// through the latter (`FS7a`). `mono` is the (shared LC6 registry, intrinsics)
/// pair: the body's own generic call sites stamp through it exactly as the
/// same-module callee path does (`user_fns.rs`) — a plain body with no generic
/// call yields an inert table, so plain providers lower byte-identically.
#[allow(clippy::too_many_arguments)] // the FS3 per-fn lowering grew the seam facts pair + the (mono, intrinsics) pair, already bundled.
fn lower_provider_fn<'a>(
    f: &'a LoadedFile,
    fn_decl: ck_syntax::FnDecl<'_>,
    ids: (FnId, FnId),
    resolved_body: &ck_resolve::ResolvedBody,
    tables: &Tables,
    scope: &ModuleScope,
    interner: &mut Interner,
    facts: (&ck_lower::RaiseFacts, SeamFacts, &ck_lower::ConstFacts),
    record_layouts: &ck_lower::layout::RecordLayouts,
    mono: (&mut MonoTable, &IntrinsicTargets),
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
    let ((raise_facts, seam, const_facts), (emit_id, orig)) = (facts, ids);
    let (mono_table, intrinsics) = mono;
    let Some(body_node) = fn_decl.body() else {
        return Ok(None);
    };
    // LC6 cross-module: a stamp substitutes the template's `Var` params by its
    // concrete type arguments (`stamp_origin`); a plain fn substitutes nothing.
    let sig = tables.signatures.fn_signature(orig);
    let stamp_args: Option<Vec<Ty>> = mono_table.stamp_origin(emit_id).map(|(_, a)| a.to_vec());
    let (subst, mut params, ret) = stamp_signature(sig, stamp_args.as_deref());
    // Ruling 3: a template never lowers as itself, and a bound stamp's
    // parameters are the argument types it was minted for.
    if stamp_args.is_none() && mono_table.is_bound_template(orig) {
        let name = interner.resolve(interner.fn_data(orig).name).to_owned();
        return Err(CompileError::Monomorphize(
            crate::compile::MonoError::UnstampedTemplate(name),
        ));
    }
    let bounds = stamp_args
        .as_deref()
        .map_or_else(Vec::new, |a| mono_table.stamp_bounds(orig, a, subst.len()));
    for (i, ty) in &bounds {
        if let Some(p) = params.get_mut(*i) {
            *p = ty.clone();
        }
    }
    let hir = lower_body(body_node, resolved_body, &f.src, interner);
    let types = typecheck::fn_body_types(
        fn_decl,
        &hir,
        resolved_body,
        orig,
        tables,
        &f.src,
        scope,
        interner,
    );
    // A stamp lowers the template body with its type args substituted (plan.md §5).
    let mut types = if stamp_args.is_some() {
        crate::compile::mono::apply_bound_stamp(types.substituted(&subst), &hir, &bounds)
    } else {
        types
    };
    // B: the provider body's own variant facts, built from its HIR (`user_fns.rs`).
    let variant_facts = provider_variant_facts(
        f,
        scope,
        &hir,
        interner,
        &tables.payload_types,
        &tables.field_types,
    );
    let stamp_cx = stamp_args.as_ref().map(|a| (orig, a.as_slice()));
    let mut stamps =
        body_generic_stamps(&hir, &types, stamp_cx, (mono_table, intrinsics), interner)?;
    // The §2a actor lifecycle in a cross-module body (an actor `spawn` impl
    // starting a child actor): settle each turbofish-pinned qualified trait
    // call to its coherence-selected impl method (`compile::mono`).
    crate::compile::mono::settle_pinned_trait_calls(
        &hir,
        &f.tree,
        &f.src,
        scope,
        tables,
        interner,
        (&mut stamps, &mut types),
    );
    // Arm the resolved-method table for THIS cross-module body (debt #35, at the
    // one site the ruled int→float law needs): a qualified trait call in a stdlib
    // impl body (the delegating `Add` impls) rewrites to its `(ImplId, method) →
    // FnId` `Call` as `main` / same-module fns do, else it lowers `Unsupported`.
    let method_impls = crate::compile::mono::method_impls_for_body(&hir, &types, interner, tables);
    // The §2a-generated `impl Actor<T>` region seats (`compile::seat_facts_for`).
    let seats = crate::compile::seat_resolve::seat_facts_for(f, resolved_body, tables);
    let body = ck_lower::lower_body_full(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        record_layouts,
        (interner.string_id(), interner.list_id()),
        &stamps,
        &method_impls,
        const_facts,
        raise_facts,
        seam.arena,
        seam.loops,
        &seats,
        ck_lower::TrailFacts::for_body(seam.trail_capacity, fn_decl.name().map(|n| n.span)),
    )
    .map_err(CompileError::Lowering)?;
    Ok(Some(LoweredUserFn {
        fn_id: emit_id,
        body,
        params,
        ret,
        src: &f.src,
        param_base: 0,
        declared_frame: super::frames::declared_frame(interner, tables, &types.frame_slots()),
        label: crate::user_fns::fn_label(fn_decl, f, stamp_args.as_deref(), interner, emit_id),
    }))
}

/// The provider body's own **variant facts** (`build_variant_facts` over its HIR,
/// `user_fns.rs`) — extracted so [`lower_provider_fn`] stays under the R4 fn-LoC
/// cap once it arms the resolved-method table (debt #35).
fn provider_variant_facts(
    f: &LoadedFile,
    scope: &ModuleScope,
    hir: &ck_hir::Body,
    interner: &mut Interner,
    payload_types: &ck_types::PayloadTypeTable,
    field_types: &ck_types::FieldTypeTable,
) -> ck_lower::VariantFacts {
    crate::compile::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        hir,
        interner,
        payload_types,
        field_types,
    )
}

/// The LC6 stamp substitution for one cross-module target: its type-argument
/// `Var → concrete` substitution (empty for a plain fn or when `stamp_args` is
/// `None`) plus the substituted parameter / return types read off the template
/// [`FnSignature`]. A stamp zips the template's `type_param_vars` against its
/// concrete arguments; a plain fn's empty subst leaves every type unchanged.
fn stamp_signature(
    sig: Option<&ck_types::FnSignature>,
    stamp_args: Option<&[Ty]>,
) -> (Vec<(TypeVarId, Ty)>, Vec<Ty>, Ty) {
    let subst: Vec<(TypeVarId, Ty)> = match (stamp_args, sig) {
        (Some(args), Some(s)) => s
            .type_param_vars()
            .into_iter()
            .zip(args.iter().cloned())
            .collect(),
        _ => Vec::new(),
    };
    let params = sig.map_or_else(Vec::new, |s| {
        s.params
            .iter()
            .map(|p| ck_types::substitute_ty(p, &subst))
            .collect()
    });
    let ret = sig.map_or(Ty::Unit, |s| ck_types::substitute_ty(&s.ret, &subst));
    (subst, params, ret)
}

/// The body's OWN LC6 generic stamps (this slice): enumerate its generic call
/// sites through the shared registry — mirroring `variant_facts`
/// (build-from-HIR, thread-down). A plain body with no generic call yields an
/// inert table, so plain providers lower byte-identically. `stamp_cx` arms the
/// cross-instantiation guard on `(orig, args)` for a stamped body. Newly minted
/// stamps enter `mono` and ride the emitted body's `user_callees` into the
/// fixpoint's next round (`record_lowered_target`), so the local `pending` is
/// unused here — the cross-module worklist is the discovery channel.
fn body_generic_stamps(
    hir: &ck_hir::Body,
    types: &ck_types::TypeckResults,
    stamp_cx: Option<(FnId, &[Ty])>,
    mono: (&mut MonoTable, &IntrinsicTargets),
    interner: &mut Interner,
) -> Result<ck_lower::GenericStamps, CompileError> {
    let (mono_table, intrinsics) = mono;
    let mut pending = Vec::new();
    stamps_for_body(
        hir,
        types,
        intrinsics,
        interner,
        mono_table,
        &mut pending,
        stamp_cx,
    )
}
