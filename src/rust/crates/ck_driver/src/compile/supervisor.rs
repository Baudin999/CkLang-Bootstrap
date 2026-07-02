//! `FS7a`'s driver half — locate the live stdlib's CkLang `Supervisor` unit and
//! emit the **freestanding actor entry**: the single-actor lifecycle runs in
//! CkLang, not in `ck_rt_run_actor`.
//!
//! The seam condition is the closure itself (the FS5-Arena precedent): a
//! closure whose `Supervisor` module declares a CkLang-bodied `fn run` plus
//! the three `= intrinsic` special forms (`dispatch` / `adopt` / `evict` —
//! desugared by the pass, [`ck_lower::SupervisorFacts`]), **and** whose
//! `Arena` module arms the FS5 alloc retarget, emits an `actor` app
//! freestanding: the `spawn` body is hoisted as an ordinary emitted user fn
//! (under a driver-minted [`FnId`], the LC7 gate's shape) and a synthetic
//! `ck_entry` Floor body calls `Supervisor::run(FuncAddr(behavior))` —
//! spawn → run → despawn and the arena install/adopt/evict/release all happen
//! inside the lowered `Supervisor.ck`. A closure without the unit
//! (`stdlib_old` — every default path) emits nothing here, so the libc actor
//! path (and its full meta-event stream) is untouched until FS7b/FS8.
//!
//! `FS7b` closed the meta-substrate half: `Supervisor.ck` itself emits the
//! 5-event lifecycle + arena events (and the crash pair on the crash path)
//! through `Meta.ck`, so the freestanding stream is shape-identical to the
//! libc actor's; the spawn body's / supervisor path's **cross-module direct
//! callees** (`Supervisor::run` → `Meta::*`) lower through the same
//! [`super::fn_main::cross_module_callees`] composition `fn main` got in FS6.
//!
//! Honest interims, stated: the crash boundary still ALSO reports on stderr +
//! exit 101 (the freestanding sink — the meta pair now precedes it);
//! mirroring the libc actor path, this path threads no LC6 stamps (a generic
//! call in a `spawn` body stays an honest discovery error) and hoists only a
//! **present** `spawn` body (an actor with no spawn slot falls back to the
//! libc trivial-behavior path).

use std::collections::HashSet;

use ck_codegen::{MemTypes, OpDispatch, UserFn};
use ck_hir::{FnData, FnId, FnKind, Interner, ItemRef, Resolution};
use ck_load::LoadedProject;
use ck_lower::floor_ir::{Body, BodyBuilder, ExprKind, Stmt, StmtKind, Terminator};
use ck_resolve::resolve_module_bodies;
use ck_span::Span;
use ck_types::Ty;

use crate::config;
use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns};

use super::fn_main::{
    body_references_fn, collect_mem_types, cross_module_callees, lower_cross_module_fns,
    lower_dispatched_providers,
};
use super::{
    ClosureAnalysis, CompileError, SeamFacts, analyze_closure, build_variant_tags,
    first_actor_decl, resolve_dispatch, typecheck, user_fn_refs,
};

/// The located CkLang supervisor unit: the entry-called `run` plus the four
/// pass-desugared special forms ([`ck_lower::SupervisorForm`]). `pub(super)`
/// since FS-test: the freestanding test path ([`super::testfloor`]) arms the
/// same special forms for `Test.ck`'s per-test supervised run.
#[derive(Clone, Copy, Debug)]
pub(super) struct SupervisorWiring {
    /// `Supervisor::run(behavior)` — the single-actor run protocol (real body).
    run: FnId,
    /// `Supervisor::dispatch(behavior)` — `= intrinsic`, pass-desugared.
    pub(super) dispatch: FnId,
    /// `Supervisor::adopt(region)` — `= intrinsic`, pass-desugared.
    pub(super) adopt: FnId,
    /// `Supervisor::evict()` — `= intrinsic`, pass-desugared.
    pub(super) evict: FnId,
    /// `Supervisor::raise_word(offset)` — `= intrinsic`, pass-desugared
    /// (`FS7b`: the teardown's raise-cell reads).
    pub(super) raise_word: FnId,
}

/// The pass's `FS7a` fact table for this closure: armed iff the live
/// `Supervisor` unit is present ([`supervisor_wiring`]), inert otherwise —
/// the same closure-is-the-seam condition the FS5 arena facts use.
fn supervisor_facts(
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> ck_lower::SupervisorFacts {
    supervisor_wiring(analysis, interner).map_or_else(ck_lower::SupervisorFacts::new, |w| {
        ck_lower::SupervisorFacts::armed(w.dispatch, w.adopt, w.evict, w.raise_word)
    })
}

/// The combined FS5-Arena + `FS7a` [`SeamFacts`] for one closure: the alloc
/// retarget from the already-located `wiring`, the supervisor special forms
/// from this closure's `Supervisor` unit. Inert halves stay inert.
pub(super) fn seam_facts(
    analysis: &ClosureAnalysis,
    wiring: Option<super::arena::ArenaWiring>,
    interner: &mut Interner,
) -> SeamFacts {
    SeamFacts {
        arena: wiring.map_or_else(ck_lower::ArenaFacts::new, |w| {
            ck_lower::ArenaFacts::armed(w.alloc)
        }),
        supervisor: supervisor_facts(analysis, interner),
        // The test-floor forms desugar only on the freestanding `ckc test`
        // path (`super::testfloor`); the run paths stay inert.
        test: ck_lower::TestFacts::new(),
    }
}

/// Locate the closure's `Supervisor` unit, if it declares the `FS7a`/`FS7b`
/// surface: a CkLang-bodied `run` and the four `= intrinsic` special forms
/// (each must be intrinsic-marked — a real-bodied `dispatch` would be an
/// ordinary fn, not a special form, and must not silently desugar).
pub(super) fn supervisor_wiring(
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Option<SupervisorWiring> {
    let module_sym = interner.intern("Supervisor");
    let module_id = analysis.linked.modules.module(module_sym)?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let lookup = |interner: &mut Interner, name: &str| {
        let sym = interner.intern(name);
        match scope.lookup(sym).map(|e| e.item) {
            Some(ItemRef::Fn(fn_id)) => Some(fn_id),
            _ => None,
        }
    };
    let run = lookup(interner, "run").filter(|f| !analysis.intrinsics.contains(*f))?;
    let dispatch = lookup(interner, "dispatch").filter(|f| analysis.intrinsics.contains(*f))?;
    let adopt = lookup(interner, "adopt").filter(|f| analysis.intrinsics.contains(*f))?;
    let evict = lookup(interner, "evict").filter(|f| analysis.intrinsics.contains(*f))?;
    let raise_word = lookup(interner, "raise_word").filter(|f| analysis.intrinsics.contains(*f))?;
    Some(SupervisorWiring {
        run,
        dispatch,
        adopt,
        evict,
        raise_word,
    })
}

/// Try to emit the app's entry `actor` **freestanding**, driven by the CkLang
/// `Supervisor::run`. `Ok(None)` falls back to the libc actor path: the
/// closure lacks the supervisor/arena units (every `stdlib_old` run), the
/// actor has no `spawn` body to hoist, or a reachable leaf is not freestanding
/// (e.g. an `Assert::*` — still a `ck_rt` leaf until FS-test).
///
/// # Errors
/// [`CompileError`] for a front-end/type diagnostic, a lowering failure, or a
/// codegen failure on the freestanding attempt itself.
pub(super) fn try_emit_app_actor_freestanding(
    loaded: &LoadedProject,
    app_root: &std::path::Path,
) -> Result<Option<Vec<u8>>, CompileError> {
    let mut interner = Interner::new();
    let analysis = analyze_closure(loaded, &mut interner);
    let Some(sup) = supervisor_wiring(&analysis, &mut interner) else {
        return Ok(None);
    };
    let Some(arena) = super::arena::arena_wiring(&analysis, &mut interner) else {
        return Ok(None);
    };
    let seam = SeamFacts {
        arena: ck_lower::ArenaFacts::armed(arena.alloc),
        supervisor: ck_lower::SupervisorFacts::armed(
            sup.dispatch,
            sup.adopt,
            sup.evict,
            sup.raise_word,
        ),
        test: ck_lower::TestFacts::new(),
    };
    let env_config = config::load_env_config(app_root, config::DEFAULT_ENV);
    let tables = typecheck::typecheck_app_closure(
        loaded,
        app_root,
        &analysis.linked,
        &analysis.effects,
        typecheck::Surface::Run,
        &mut interner,
    )?;

    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(actor) = first_actor_decl(&f.tree) else {
            continue;
        };
        let Some(module_id) = f
            .module_name()
            .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = analysis.linked.modules.scope(module_id) else {
            continue;
        };
        let Some(body_node) = actor.spawn_slots().next().and_then(|s| s.body()) else {
            // No spawn body to hoist: the libc path's trivial (null-pointer)
            // behavior stays the honest shape until FS8 widens this seam.
            return Ok(None);
        };
        let resolved = resolve_module_bodies(
            &f.tree,
            &f.src,
            scope,
            &analysis.linked.modules,
            &analysis.effects,
            &mut interner,
        );
        let parts = EmitParts {
            loaded,
            analysis: &analysis,
            tables: &tables,
            seam,
            env_config: &env_config,
            wiring: (sup, arena),
        };
        return emit_freestanding_actor((f, scope, &resolved, body_node), &parts, &mut interner);
    }
    Ok(None)
}

/// The closure-wide inputs [`emit_freestanding_actor`] threads beside the
/// per-actor module context (bundled under the R4 argument cap).
struct EmitParts<'a> {
    loaded: &'a LoadedProject,
    analysis: &'a ClosureAnalysis,
    tables: &'a super::Tables,
    seam: SeamFacts,
    env_config: &'a config::EnvConfig,
    wiring: (SupervisorWiring, super::arena::ArenaWiring),
}

/// Lower the spawn body as the hoisted behavior, gather every reachable fn
/// (same-module callees, dispatched providers, the supervisor + arena floor
/// units), and emit the freestanding object whose `ck_entry` is the synthetic
/// `Supervisor::run(FuncAddr(behavior))` call. `Ok(None)` when a reachable
/// leaf is not freestanding (the caller falls back to the libc actor path).
fn emit_freestanding_actor(
    module: (
        &ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        &ck_resolve::ResolvedModule,
        &ck_syntax::SyntaxNode,
    ),
    parts: &EmitParts<'_>,
    interner: &mut Interner,
) -> Result<Option<Vec<u8>>, CompileError> {
    let (f, scope, resolved, body_node) = module;
    let floor = lower_behavior_floor((f, scope, resolved, body_node), parts, interner)?;
    let reached = lower_reachable_fns((f, scope, resolved), &floor, parts, interner)?;

    // The hoisted behavior: an ordinary emitted user fn under a driver-minted
    // FnId (the LC7 gate's shape — no params, `Unit` return).
    let span = body_node.span;
    let behavior_name = interner.intern("ck_actor_behavior");
    let behavior_id = interner.alloc_fn(FnData {
        name: behavior_name,
        span,
        kind: FnKind::Regular,
    });
    let mut all_user_fns = vec![UserFn {
        fn_id: behavior_id,
        body: &floor,
        src: &f.src,
        params: &[],
        ret: Ty::Unit,
        param_base: 0,
    }];
    all_user_fns.extend(user_fn_refs(&reached.user_fns));
    all_user_fns.extend(user_fn_refs(&reached.provider_fns));
    all_user_fns.extend(user_fn_refs(&reached.floor_fns));

    let entry = entry_body(behavior_id, parts.wiring.0.run, span);
    // The durable link-mode predicate: every reachable intrinsic leaf must be
    // freestanding, or the caller keeps the libc actor path (`stdlib.md` §8).
    if !ck_codegen::fn_main_is_freestanding(
        &entry,
        &all_user_fns,
        &reached.dispatch,
        &parts.analysis.intrinsics,
    ) {
        return Ok(None);
    }
    let variants = build_variant_tags(interner);
    ck_codegen::emit_fn_main_object_freestanding(
        &entry,
        &f.src,
        &parts.analysis.intrinsics,
        &reached.dispatch,
        &all_user_fns,
        parts.analysis.asserts,
        &variants,
        &reached.mem_types,
        false,
        // No entry-prologue install: `Supervisor::run` owns the arena's whole
        // install/adopt/evict/release lifecycle in CkLang.
        None,
    )
    .map(Some)
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// Everything the hoisted behavior reaches, lowered: the same-module callees
/// (no LC6 stamps — mirroring the libc actor path), the compile-time dispatch,
/// the FS3 dispatched CkLang providers, the floor units (`Supervisor::run`
/// always — its body pulls `Arena::install` transitively; `Arena::alloc` iff
/// anything allocates), and the merged FS4 turbofish widths.
struct ReachableFns<'a> {
    user_fns: Vec<LoweredUserFn<'a>>,
    provider_fns: Vec<LoweredUserFn<'a>>,
    floor_fns: Vec<LoweredUserFn<'a>>,
    dispatch: OpDispatch,
    mem_types: MemTypes,
}

/// Discover + lower every fn the behavior floor reaches (see [`ReachableFns`])
/// — the `fn main` support tiers, re-composed for the actor entry.
fn lower_reachable_fns<'a>(
    module: (
        &'a ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        &ck_resolve::ResolvedModule,
    ),
    floor: &Body,
    parts: &EmitParts<'a>,
    interner: &mut Interner,
) -> Result<ReachableFns<'a>, CompileError> {
    let (f, scope, resolved) = module;
    let (sup, arena) = parts.wiring;
    let cx = DiscoveryCx {
        tree: &f.tree,
        src: &f.src,
        scope,
        resolved,
        intrinsics: &parts.analysis.intrinsics,
        tables: parts.tables,
        seam: parts.seam,
    };
    let mut mono = super::mono::MonoTable::new();
    let user_fns = collect_user_fns(floor, &cx, interner, &mut mono, Vec::new())?;
    let label = f.path.display().to_string();
    let dispatch = resolve_dispatch(
        floor,
        &user_fns,
        &parts.analysis.providers,
        parts.env_config,
        interner,
        &label,
        parts.analysis.asserts,
    )?;
    let mut mem_types = MemTypes::new();
    let mem_bodies: Vec<&Body> = std::iter::once(floor)
        .chain(user_fns.iter().map(|u| &u.body))
        .collect();
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        &mem_bodies,
        interner,
        &mut mem_types,
    );
    let provider_fns = lower_dispatched_providers(
        &dispatch,
        parts.loaded,
        parts.analysis,
        parts.tables,
        interner,
        parts.seam,
        &mut mem_types,
    )?;
    let floor_fns = lower_cross_module_fns(
        floor_targets(floor, (&user_fns, &provider_fns), parts, (sup, arena)),
        parts.loaded,
        parts.analysis,
        parts.tables,
        interner,
        parts.seam,
        &mut mem_types,
    )?;
    Ok(ReachableFns {
        user_fns,
        provider_fns,
        floor_fns,
        dispatch,
        mem_types,
    })
}

/// The cross-module target set the actor entry seeds the FS3 fixpoint with:
/// `Supervisor::run` always, the `FS7b` cross-module direct callees of the
/// behavior floor / same-module callees / providers (`Meta::crashed(…)` — the
/// SAME [`cross_module_callees`] composition the `fn main` path got in FS6;
/// the fixpoint then pulls `Supervisor::run`'s own `Meta::*` emit callees
/// transitively), and `Arena::alloc` iff anything allocates.
fn floor_targets(
    floor: &Body,
    lowered: (&[LoweredUserFn<'_>], &[LoweredUserFn<'_>]),
    parts: &EmitParts<'_>,
    wiring: (SupervisorWiring, super::arena::ArenaWiring),
) -> HashSet<FnId> {
    let (user_fns, provider_fns) = lowered;
    let (sup, arena) = wiring;
    let mut targets: HashSet<FnId> = std::iter::once(sup.run).collect();
    targets.extend(cross_module_callees(
        floor,
        user_fns,
        provider_fns,
        (&parts.analysis.intrinsics, Some(arena)),
    ));
    if std::iter::once(floor)
        .chain(user_fns.iter().map(|u| &u.body))
        .chain(provider_fns.iter().map(|u| &u.body))
        .any(|b| body_references_fn(b, arena.alloc))
    {
        targets.insert(arena.alloc);
    }
    targets
}

/// Lower the actor's `spawn` slot body to typed Floor IR with the armed seam
/// facts — the freestanding twin of the libc path's spawn lowering (LC1 typed,
/// LC10 raise facts, real variant facts; binder names not threaded, matching
/// the actor path).
fn lower_behavior_floor(
    module: (
        &ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        &ck_resolve::ResolvedModule,
        &ck_syntax::SyntaxNode,
    ),
    parts: &EmitParts<'_>,
    interner: &mut Interner,
) -> Result<Body, CompileError> {
    let (f, scope, resolved, body_node) = module;
    let resolved_body = resolved
        .slot_bodies
        .get(&body_node.span)
        .ok_or_else(|| CompileError::Codegen("ckc: actor `spawn` has no resolved body".into()))?;
    let hir = ck_resolve::lower_body(body_node, resolved_body, &f.src, interner);
    let types = typecheck::slot_body_types(
        &hir,
        body_node,
        resolved_body,
        parts.tables,
        &f.src,
        scope,
        interner,
    );
    let raise_facts =
        super::raise::build_raise_facts(interner, &parts.tables.field_types, resolved);
    let variant_facts = super::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        &hir,
        interner,
        &parts.tables.payload_types,
    );
    ck_lower::lower_body_full(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        &ck_lower::GenericStamps::default(),
        &raise_facts,
        parts.seam.arena,
        parts.seam.supervisor,
        parts.seam.test,
    )
    .map_err(|e| super::lowering_failed(&e))
}

/// The synthetic `ck_entry` Floor body — the whole freestanding actor entry:
/// `Supervisor::run(FuncAddr(behavior)); return`. Constructed at the driver
/// level exactly as the LC7 gate constructs its shape; every node carries the
/// spawn body's real source span (the projection).
fn entry_body(behavior: FnId, run: FnId, span: Span) -> Body {
    let mut b = BodyBuilder::new(span);
    let entry = b.entry();
    let fn_addr = b.alloc(ExprKind::FuncAddr { func: behavior }, span);
    let callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(run))), span);
    let call = b.alloc(
        ExprKind::Call {
            callee,
            args: vec![fn_addr],
        },
        span,
    );
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Expr(call),
            span,
        },
    );
    b.terminate(entry, Terminator::Return(None));
    b.finish()
}
