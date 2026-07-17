//! The **FS3 cross-module lowering fixpoint**, split out of
//! [`super::fn_main`] (R3, the file-LoC cap — `MA3a`'s closure-global raise
//! facts tipped it): lower an arbitrary cross-module target set as codegen
//! user fns. Every entry path rides it — the dispatched CkLang providers
//! (FS3), the arena unit (FS5-Arena), the supervisor/test floors
//! (`FS7a`/FS-test), and any direct cross-module callee (FS6's
//! `Meta::crashed`, `MA3a`'s `Mailbox::*`).

use ck_codegen::MemTypes;
use ck_hir::{FnId, Interner, ModuleScope};
use ck_load::LoadedFile;
use ck_load::LoadedProject;
use ck_resolve::{lower_body, resolve_module_bodies};
use ck_types::Ty;

use crate::user_fns::LoweredUserFn;

use super::fn_main::collect_mem_types;
use super::{ClosureAnalysis, CompileError, SeamFacts, Tables, lowering_failed, typecheck};

/// Lower an arbitrary cross-module target set as codegen user fns — the FS3
/// provider fixpoint, generalized so FS5-Arena's `Arena::{alloc, install}`
/// lower through the SAME machinery: locate each target `FnId`'s declaration
/// in whatever closure module holds it, resolve that module's bodies, lower
/// the body, and queue its transitive `Item(Fn)` callees (a bounded fixpoint
/// over `done`). Each module's `Memory` turbofish widths merge into
/// `mem_types` (the FS4 map is span-keyed, so per-module entries compose).
#[allow(clippy::too_many_arguments)] // the FS3 fixpoint's inputs grew the (seam facts, mem-type sink) pair; the accumulators already ride a tuple.
pub(super) fn lower_cross_module_fns<'a>(
    mut targets: std::collections::HashSet<FnId>,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    seam: SeamFacts,
    mem_types: &mut MemTypes,
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let mut done: std::collections::HashSet<FnId> = std::collections::HashSet::new();
    let mut out: Vec<LoweredUserFn<'a>> = Vec::new();

    // B (FC-a cross-module): the SAME shared value-type ABI table `fn main` and
    // its same-module callees lower under (`user_fns.rs` `build_abi_layouts`),
    // built once here where `interner` + `tables` are in hand and threaded into
    // every provider body — so a stdlib- or foreign-module record crosses the
    // boundary + projects by the same layout the caller uses, never an empty one.
    let record_layouts = crate::compile::record_abi::build_abi_layouts(interner, tables);

    while !targets.is_empty() {
        let mut next: std::collections::HashSet<FnId> = std::collections::HashSet::new();
        for f in loaded.module_files() {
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
            )?;
        }
        // Only carry forward callees not yet lowered; targets never found in any
        // module (a cross-dependency gap) drop out — guaranteeing termination.
        targets = next.into_iter().filter(|t| !done.contains(t)).collect();
    }
    Ok(out)
}

/// Lower the subset of `targets` declared in one closure module `f`: resolve the
/// module's bodies once, then lower each target fn's body **typed** (LC1 — its
/// `TypeckResults` re-checked against the project-global `tables`; a stdlib
/// provider body's diagnostics reconcile against the stdlib's own `trap.md`, so
/// the re-check surfaces nothing new), recording it into `out`, marking it
/// `done`, and queuing its `Item(Fn)` callees in `next`. A module holding none
/// of the targets is a cheap early return. `acc` is `(done, next, out)` — the
/// fixpoint's shared accumulators.
#[allow(clippy::too_many_arguments)] // the FS3 per-module fixpoint step grew the (seam facts, mem-type sink) pair; the accumulators already ride a tuple.
fn lower_module_targets<'a>(
    f: &'a LoadedFile,
    targets: &std::collections::HashSet<FnId>,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    acc: (
        &mut std::collections::HashSet<FnId>,
        &mut std::collections::HashSet<FnId>,
        &mut Vec<LoweredUserFn<'a>>,
    ),
    seam: SeamFacts,
    mem_types: &mut MemTypes,
    record_layouts: &ck_lower::layout::RecordLayouts,
) -> Result<(), CompileError> {
    let (done, next, out) = acc;
    let Some((scope, decls, here)) = module_targets_here(f, targets, analysis, interner) else {
        return Ok(());
    };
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
    for t in here {
        // `done` is marked only after a successful lowering (below) so a bodiless
        // `.ckh` header decl skips unmarked and its `.ck` impl body still lowers.
        if done.contains(&t) {
            continue;
        }
        let Some(&idx) = resolved.bodies_by_fn.get(&t) else {
            continue;
        };
        let Some(fn_decl) = decls.get(&t).copied() else {
            continue;
        };
        let Some(lowered) = lower_provider_fn(
            f,
            fn_decl,
            t,
            &resolved.bodies[idx],
            tables,
            scope,
            interner,
            (&raise_facts, seam),
            record_layouts,
        )?
        else {
            continue;
        };
        done.insert(t);
        record_lowered_target(
            lowered,
            (f, scope),
            analysis,
            interner,
            (done, next, out),
            mem_types,
        );
    }
    Ok(())
}

/// Locate the subset of `targets` declared in one closure module `f`: the
/// module's merged scope, its `FnId → FnDecl` map, and the target ids found
/// here. `None` when the file names no linked module or holds none of the
/// targets — [`lower_module_targets`]' cheap early return.
fn module_targets_here<'a, 'b>(
    f: &'a LoadedFile,
    targets: &std::collections::HashSet<FnId>,
    analysis: &'b ClosureAnalysis,
    interner: &mut Interner,
) -> Option<(
    &'b ModuleScope,
    std::collections::HashMap<FnId, ck_syntax::FnDecl<'a>>,
    Vec<FnId>,
)> {
    let module_id = f
        .module_name()
        .and_then(|m| analysis.linked.modules.module(interner.intern(m)))?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let decls = crate::user_fns::fn_decls_by_id(&f.tree, &f.src, scope, interner);
    let here: Vec<FnId> = targets
        .iter()
        .copied()
        .filter(|t| decls.contains_key(t))
        .collect();
    if here.is_empty() {
        return None;
    }
    Some((scope, decls, here))
}

/// Record one lowered cross-module fn into the fixpoint's accumulators: merge
/// its module's FS4 `Memory` turbofish widths (read off ITS module CST), queue
/// its not-yet-lowered `Item(Fn)` callees, and keep the lowered body. `acc` is
/// the same `(done, next, out)` triple [`lower_module_targets`] threads.
fn record_lowered_target<'a>(
    lowered: LoweredUserFn<'a>,
    module: (&LoadedFile, &ModuleScope),
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    acc: (
        &mut std::collections::HashSet<FnId>,
        &mut std::collections::HashSet<FnId>,
        &mut Vec<LoweredUserFn<'a>>,
    ),
    mem_types: &mut MemTypes,
) {
    let (f, scope) = module;
    let (done, next, out) = acc;
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        &[&lowered.body],
        interner,
        mem_types,
    );
    for c in crate::user_fns::user_callees(&lowered.body, &analysis.intrinsics) {
        if !done.contains(&c) {
            next.insert(c);
        }
    }
    out.push(lowered);
}

/// Lower one cross-module target fn's body to an owned [`LoweredUserFn`] —
/// **typed** (LC1: its `TypeckResults` re-checked against the project-global
/// `tables` for this exact HIR body; a stdlib body's diagnostics reconcile
/// against the stdlib's own `trap.md`, so the re-check surfaces nothing new).
/// `Ok(None)` for a bodiless decl (already diagnosed upstream). `facts` is
/// the (module raise facts, seam facts) pair — `Arena::alloc`'s OOM
/// `Panic::raise` desugars through the former (FS5-Arena), `Supervisor.ck`'s
/// special forms through the latter (`FS7a`); the variant-fact
/// table stays empty as before LC2 (a stdlib body's bare-`Bool` `match`
/// needs none; a variant `match` would fail honestly).
#[allow(clippy::too_many_arguments)] // the FS3 per-fn lowering grew the seam facts pair, already bundled.
fn lower_provider_fn<'a>(
    f: &'a LoadedFile,
    fn_decl: ck_syntax::FnDecl<'_>,
    fn_id: FnId,
    resolved_body: &ck_resolve::ResolvedBody,
    tables: &Tables,
    scope: &ModuleScope,
    interner: &mut Interner,
    facts: (&ck_lower::RaiseFacts, SeamFacts),
    record_layouts: &ck_lower::layout::RecordLayouts,
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
    let (raise_facts, seam) = facts;
    let Some(body_node) = fn_decl.body() else {
        return Ok(None);
    };
    let sig = tables.signatures.fn_signature(fn_id);
    let params = sig.map(|s| s.params.clone()).unwrap_or_default();
    let ret = sig.map_or(Ty::Unit, |s| s.ret.clone());
    let hir = lower_body(body_node, resolved_body, &f.src, interner);
    let types = typecheck::fn_body_types(
        fn_decl,
        &hir,
        resolved_body,
        fn_id,
        tables,
        &f.src,
        scope,
        interner,
    );
    // B: the provider body's own variant facts (FC-b mixed-union crossings), built
    // from its HIR exactly as the same-module callee path does (`user_fns.rs`); a
    // record-only provider builds an inert table. Generic stamps stay empty —
    // cross-module generic monomorphization is out of LC6's same-module frame.
    let variant_facts = crate::compile::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        &hir,
        interner,
        &tables.payload_types,
    );
    let body = ck_lower::lower_body_full(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        record_layouts,
        (interner.string_id(), interner.empty_string_id()),
        &ck_lower::GenericStamps::default(),
        raise_facts,
        seam.arena,
        seam.supervisor,
        seam.test,
        seam.loops,
        &ck_lower::StateFacts::default(),
        seam.scheduler,
    )
    .map_err(|e| lowering_failed(&e))?;
    Ok(Some(LoweredUserFn {
        fn_id,
        body,
        params,
        ret,
        src: &f.src,
        param_base: 0,
    }))
}
