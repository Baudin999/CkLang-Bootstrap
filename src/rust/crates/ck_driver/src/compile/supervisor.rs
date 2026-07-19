//! ⚠ NOT CORRECT (architecture): this driver hand-synthesizes the actor
//! `ck_entry` as Floor IR (`entry_body` → `Supervisor::run(FuncAddr(behavior))`
//! via `BodyBuilder`). The vision is that the entry is `Bootstrap.ck` SOURCE
//! (`let s = Supervisor::spawn(); s.run(Main)`), flowing through the normal
//! front-end — and `Supervisor` is an ACTOR, not a flat `run` protocol. The
//! hand-built-IR entry is a temporary drift, not the design. See
//! docs/bootstrap.md §§3, 6. STILL NEEDS TO BE BUILT.
//!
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
//! inside the lowered `Supervisor.ck`. Since FS8 this is the ONLY actor path —
//! a closure without the floor units is an honest compile error.
//!
//! `FS7b` closed the meta-substrate half: `Supervisor.ck` itself emits the
//! 5-event lifecycle + arena events (and the crash pair on the crash path)
//! through `Meta.ck`, so the freestanding stream is shape-identical to the
//! libc actor's; the spawn body's / supervisor path's **cross-module direct
//! callees** (`Supervisor::run` → `Meta::*`) lower through the same
//! [`super::fn_main::cross_module_callees`] composition `fn main` got in FS6.
//!
//! Honest interims, stated: the crash boundary still ALSO reports on stderr +
//! exit 101 (the freestanding sink — the meta pair precedes it); this path
//! threads no LC6 stamps (a generic call in a `spawn` body stays an honest
//! discovery error). An actor with no `spawn` slot runs an EMPTY behavior —
//! the trivial lifecycle, supervisor-owned like every other.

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

use super::cross_module::lower_cross_module_fns;
use super::fn_main::{
    body_references_fn, collect_mem_types, cross_module_callees, lower_dispatched_providers,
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
        loops: super::arena::bounds_wiring(analysis, interner)
            .map_or_else(ck_lower::LoopFacts::new, ck_lower::LoopFacts::armed),
        scheduler: super::kernel::scheduler_facts(analysis, interner),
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

/// Emit the app's entry `actor` **freestanding**, driven by the CkLang
/// `Supervisor::run` — the one actor path since FS8.
///
/// # Errors
/// [`CompileError`] for a front-end/type diagnostic, a lowering failure, a
/// codegen failure, or a closure whose stdlib lacks the CkLang
/// `Supervisor.ck`/`Arena.ck` floor units (there is no libc actor path).
pub(super) fn emit_app_actor_freestanding(
    loaded: &LoadedProject,
    app_root: &std::path::Path,
    opt: ck_codegen::BackendOpt,
) -> Result<Vec<u8>, CompileError> {
    let mut interner = Interner::new();
    let analysis = analyze_closure(loaded, &mut interner, opt);
    let Some(sup) = supervisor_wiring(&analysis, &mut interner) else {
        return Err(missing_floor("Supervisor.ck"));
    };
    let Some(arena) = super::arena::arena_wiring(&analysis, &mut interner) else {
        return Err(missing_floor("Arena.ck"));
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
        loops: super::arena::bounds_wiring(&analysis, &mut interner)
            .map_or_else(ck_lower::LoopFacts::new, ck_lower::LoopFacts::armed),
        scheduler: super::kernel::scheduler_facts(&analysis, &mut interner),
    };
    let env_config = config::load_env_config(app_root, config::DEFAULT_ENV);
    let tables = typecheck::typecheck_app_closure(
        loaded,
        app_root,
        None,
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
        let parts = EmitParts {
            loaded,
            analysis: &analysis,
            tables: &tables,
            seam,
            env_config: &env_config,
            wiring: (sup, arena),
        };
        return emit_entry_actor_module((f, scope, actor), &parts, &mut interner);
    }
    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to run",
        app_root.display()
    )))
}

/// Emit ONE located entry-actor module: resolve its bodies, hoist its
/// `MA3c-1` receive handlers, and hand both to [`emit_freestanding_actor`].
/// Split from [`emit_app_actor_freestanding`]'s file loop under the R4
/// function-LoC cap.
fn emit_entry_actor_module(
    module: (
        &ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        ck_syntax::ActorDecl<'_>,
    ),
    parts: &EmitParts<'_>,
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let (f, scope, actor) = module;
    // An actor with no `spawn` slot at all runs an EMPTY behavior — the
    // trivial lifecycle (spawn → nothing → despawn), same as an empty
    // `spawn() {}` body; the supervisor still owns install/evict/events.
    let body_node = actor.spawn_slots().next().and_then(|s| s.body());
    let resolved = resolve_module_bodies(
        &f.tree,
        &f.src,
        scope,
        &parts.analysis.linked.modules,
        &parts.analysis.effects,
        interner,
    );
    // MA3c-1: a declared `receive<T>` slot COMPILES — hoist each body into a
    // handler fn under the two-word `(state_region, msg_word)` ABI and
    // settle the entry actor's tag → handler dispatch table. The handlers
    // join the emitted user-fn set below; nothing calls them at runtime
    // until MA3c-2's kernel dispatches off the table.
    let hoist_cx = super::receive::HoistCx {
        tables: parts.tables,
        seam: parts.seam,
        may_raise: &parts.analysis.may_raise,
    };
    let hoisted =
        super::receive::hoist_receive_handlers((f, scope, &resolved), actor, &hoist_cx, interner)?;
    emit_freestanding_actor(
        (f, scope, &resolved, body_node),
        actor,
        hoisted,
        parts,
        interner,
    )
}

/// The honest FS8 error for a closure whose stdlib lacks a CkLang floor unit:
/// the stdlib IS the interface — there is no Rust runtime to fall back to.
fn missing_floor(unit: &str) -> CompileError {
    CompileError::FrontEnd(format!(
        "ckc: the stdlib closure does not ship {unit} — the freestanding floor \
         is required (the libc/`ck_rt` fallback was deleted at FS8); pass \
         `--stdlib` pointing at the live stdlib"
    ))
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

/// Lower the spawn body as the hoisted behavior (an absent `spawn` slot is an
/// empty behavior), gather every reachable fn (same-module callees, dispatched
/// providers, the supervisor + arena floor units, the `MA3c-1` hoisted receive
/// handlers), and emit the freestanding object whose `ck_entry` is the
/// synthetic `Supervisor::run(FuncAddr(behavior))` call. A reachable leaf with
/// no freestanding lowering fails inside codegen, honestly.
///
/// `MA3c-2a`: an actor WITH a `state` block dispatches the driver-synthesized
/// **state-init wrapper** as its behavior — reserve the state block (the
/// cursor write to the post-state watermark), store each field's default,
/// then call the user's `spawn` body, itself hoisted as an ordinary emitted
/// user fn (`ck_spawn_body` — the receive-handler precedent, so its callees,
/// effect dispatch, and mem types ride the same compositions). An actor
/// WITHOUT state keeps the exact pre-slice shape.
fn emit_freestanding_actor(
    module: (
        &ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        &ck_resolve::ResolvedModule,
        Option<&ck_syntax::SyntaxNode>,
    ),
    actor: ck_syntax::ActorDecl<'_>,
    hoisted: super::receive::HoistedReceives<'_>,
    parts: &EmitParts<'_>,
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let (f, scope, resolved, body_node) = module;
    let span = body_node.map_or(f.tree.span, |n| n.span);
    let dispatch_table = hoisted.dispatch;
    let mut hoisted_fns = hoisted.handlers;
    let floor = state_behavior(
        module,
        (actor, &dispatch_table),
        &mut hoisted_fns,
        parts,
        interner,
    )?;
    // The hoisted receive handlers (and the MA3c-2a hoisted spawn body, and
    // since MA3c-2b the kernel actor's compiler-built dispatch ROUTER) ride
    // the user-fn set: their same-module callees are discovered like the
    // behavior's, effect dispatch and mem types walk them, and codegen emits
    // them beside every other user fn.
    let reached = lower_reachable_fns((f, scope, resolved), &floor, hoisted_fns, parts, interner)?;

    // The hoisted behavior: an ordinary emitted user fn under a driver-minted
    // FnId (the LC7 gate's shape — no params, `Unit` return).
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
        &parts.analysis.reshape,
        false,
        // No entry-prologue install: `Supervisor::run` owns the arena's whole
        // install/adopt/evict/release lifecycle in CkLang.
        None,
        // The `--opt` level rides the closure analysis (one chokepoint,
        // `analyze_closure`); a backend setting, not a lowering fact.
        parts.analysis.opt,
    )
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// The `MA3c-2a`/`MA3c-2b` behavior pipeline (split from
/// [`emit_freestanding_actor`] under the R4 function-LoC cap): read +
/// validate the state layout, lift the state-field type seeds, lower the
/// spawn body (an absent `spawn` slot is an empty behavior spanned at the
/// file root, the projection invariant), then route: an actor declaring the
/// kernel wiring convention (BOTH `mailbox`/`clock` `Region` state fields)
/// gets the kernel behavior ([`kernel_wrapped_behavior`]); everything else
/// keeps the `MA3c-2a` shape ([`state_wrapped_behavior`]).
fn state_behavior<'src>(
    module: (
        &'src ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        &ck_resolve::ResolvedModule,
        Option<&ck_syntax::SyntaxNode>,
    ),
    actor_in: (ck_syntax::ActorDecl<'_>, &super::receive::ReceiveDispatch),
    hoisted_fns: &mut Vec<LoweredUserFn<'src>>,
    parts: &EmitParts<'_>,
    interner: &mut Interner,
) -> Result<Body, CompileError> {
    let (f, scope, resolved, body_node) = module;
    let (actor, dispatch) = actor_in;
    let layout = super::state::read_state_layout(actor, &f.src, scope, interner)?;
    let seeds = ck_types::actor_state_seeds(actor, &f.src, scope, interner);
    let spawn_floor = match body_node {
        Some(node) => lower_behavior_floor(
            (f, scope, resolved, node),
            (&layout, &seeds),
            parts,
            interner,
        )?,
        None => empty_behavior_body(f.tree.span),
    };
    let span = body_node.map_or(f.tree.span, |n| n.span);
    if let Some(handles) = super::kernel::kernel_handle_offsets(actor, &f.src, scope, interner)? {
        return kernel_wrapped_behavior(
            (&layout, spawn_floor, dispatch),
            handles,
            (span, &f.src),
            hoisted_fns,
            parts,
            interner,
        );
    }
    Ok(state_wrapped_behavior(
        &layout,
        spawn_floor,
        (span, &f.src),
        hoisted_fns,
        interner,
    ))
}

/// The `MA3c-2a` behavior selection (split from [`emit_freestanding_actor`]
/// under the R4 function-LoC cap): an actor WITHOUT state keeps the spawn
/// floor as its behavior (the exact pre-slice shape); an actor WITH state
/// hoists a non-empty spawn floor as the ordinary user fn `ck_spawn_body`
/// (pushed onto `hoisted_fns`, the receive-handler channel) and returns the
/// driver-synthesized state-init wrapper as the dispatched behavior.
fn state_wrapped_behavior<'src>(
    layout: &super::state::StateLayout,
    spawn_floor: Body,
    at: (Span, &'src str),
    hoisted_fns: &mut Vec<LoweredUserFn<'src>>,
    interner: &mut Interner,
) -> Body {
    let (span, _) = at;
    if layout.is_empty() {
        return spawn_floor;
    }
    let spawn_id = hoist_spawn_fn(spawn_floor, at, hoisted_fns, interner);
    super::state::state_init_behavior(layout, spawn_id, span)
}

/// The `MA3c-2b` kernel behavior: locate the kernel wiring (an honest
/// missing-floor error without the live `Scheduler.ck`), hoist the spawn
/// body, synthesize the dispatch ROUTER over the actor's tag → handler
/// table (an ordinary emitted user fn, `ck_receive_router` — the
/// driver-settled-data mechanism, no new leaf), and return the kernel
/// wrapper as the dispatched behavior.
fn kernel_wrapped_behavior<'src>(
    inputs: (
        &super::state::StateLayout,
        Body,
        &super::receive::ReceiveDispatch,
    ),
    handles: (u32, u32),
    at: (Span, &'src str),
    hoisted_fns: &mut Vec<LoweredUserFn<'src>>,
    parts: &EmitParts<'_>,
    interner: &mut Interner,
) -> Result<Body, CompileError> {
    let (layout, spawn_floor, dispatch) = inputs;
    let (span, src) = at;
    let Some(kernel) = super::kernel::kernel_wiring(parts.analysis, interner) else {
        return Err(missing_floor("Scheduler.ck"));
    };
    let spawn_id = hoist_spawn_fn(spawn_floor, at, hoisted_fns, interner);
    let router = super::kernel::router_body(
        dispatch,
        kernel.scheduler.bad_tag,
        layout.watermark(),
        span,
        &interner.settle_leaf_reprs(),
    );
    let router_name = interner.intern("ck_receive_router");
    let router_id = interner.alloc_fn(FnData {
        name: router_name,
        span,
        kind: FnKind::Regular,
    });
    hoisted_fns.push(LoweredUserFn {
        fn_id: router_id,
        body: router,
        params: vec![],
        ret: Ty::Unit,
        src,
        param_base: 0,
    });
    // The kernel wrapper binds `Region`-returning installs (`Mailbox`/`Clock`)
    // and passes three `Region` values to `Scheduler::run`: it must carry the
    // same return-type + record-ABI facts a lowered body carries, so codegen's
    // generic multi-word repack / flatten (FC-a) handles the two-word `Region`.
    let region_ty = parts
        .tables
        .signatures
        .fn_signature(parts.wiring.1.install)
        .map_or(Ty::Unknown, |s| s.ret.clone());
    let record_layouts = super::record_abi::build_abi_layouts(interner, parts.tables);
    Ok(super::kernel::kernel_behavior(
        layout,
        spawn_id,
        (&kernel, router_id),
        handles,
        (span, (region_ty, record_layouts)),
        &interner.settle_leaf_reprs(),
    ))
}

/// Hoist a non-empty spawn floor as the ordinary emitted user fn
/// `ck_spawn_body` (pushed onto `hoisted_fns`, the receive-handler channel),
/// returning its minted [`FnId`]; `None` for an absent/empty spawn.
fn hoist_spawn_fn<'src>(
    spawn_floor: Body,
    at: (Span, &'src str),
    hoisted_fns: &mut Vec<LoweredUserFn<'src>>,
    interner: &mut Interner,
) -> Option<FnId> {
    let (span, src) = at;
    if spawn_floor.is_empty() {
        return None;
    }
    let name = interner.intern("ck_spawn_body");
    let fn_id = interner.alloc_fn(FnData {
        name,
        span,
        kind: FnKind::Regular,
    });
    hoisted_fns.push(LoweredUserFn {
        fn_id,
        body: spawn_floor,
        params: vec![],
        ret: Ty::Unit,
        src,
        param_base: 0,
    });
    Some(fn_id)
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
/// — the `fn main` support tiers, re-composed for the actor entry. The
/// `MA3c-1` hoisted receive handlers are folded INTO the user-fn set here:
/// their same-module callees are discovered exactly like the behavior's
/// (deduped by [`FnId`] against the behavior's own), and the handlers then
/// join `user_fns` so every downstream composition — effect dispatch, mem
/// types, the `FS7b` cross-module seed, the alloc check, emission — walks
/// them without a parallel channel.
fn lower_reachable_fns<'a>(
    module: (
        &'a ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        &ck_resolve::ResolvedModule,
    ),
    floor: &Body,
    handlers: Vec<LoweredUserFn<'a>>,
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
        may_raise: &parts.analysis.may_raise,
    };
    let mut mono = super::mono::MonoTable::new();
    let mut user_fns = collect_user_fns(floor, &cx, interner, &mut mono, Vec::new())?;
    fold_in_handlers(&mut user_fns, handlers, (&cx, &mut mono), interner)?;
    let label = f.path.display().to_string();
    let dispatch = resolve_dispatch(
        floor,
        &user_fns,
        &parts.analysis.providers,
        parts.env_config,
        interner,
        &label,
        &f.src,
        parts.analysis.asserts,
    )?;
    let mut mem_types = MemTypes::new();
    let mem_bodies: Vec<(Option<FnId>, &Body)> = std::iter::once((None, floor))
        .chain(user_fns.iter().map(|u| (Some(u.fn_id), &u.body)))
        .collect();
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        &mem_bodies,
        interner,
        (&parts.tables.field_types, &f.path),
        &mut mem_types,
    )?;
    let provider_fns = lower_dispatched_providers(
        &dispatch,
        parts.loaded,
        parts.analysis,
        parts.tables,
        interner,
        parts.seam,
        &mut mem_types,
        &mut mono,
    )?;
    let floor_fns = lower_cross_module_fns(
        floor_targets(floor, (&user_fns, &provider_fns), parts, (sup, arena)),
        parts.loaded,
        parts.analysis,
        parts.tables,
        interner,
        parts.seam,
        &mut mem_types,
        &mut mono,
    )?;
    Ok(ReachableFns {
        user_fns,
        provider_fns,
        floor_fns,
        dispatch,
        mem_types,
    })
}

/// Fold the `MA3c-1` hoisted receive handlers into the discovered user-fn
/// set: each handler's same-module callees are discovered exactly like the
/// behavior's (deduped by [`FnId`] against what the behavior already
/// pulled), then the handlers themselves join the set. Split from
/// [`lower_reachable_fns`] under the R4 function-LoC cap.
fn fold_in_handlers<'a>(
    user_fns: &mut Vec<LoweredUserFn<'a>>,
    handlers: Vec<LoweredUserFn<'a>>,
    discovery: (&DiscoveryCx<'a, '_>, &mut super::mono::MonoTable),
    interner: &mut Interner,
) -> Result<(), CompileError> {
    let (cx, mono) = discovery;
    for handler in &handlers {
        let discovered = collect_user_fns(&handler.body, cx, interner, mono, Vec::new())?;
        for d in discovered {
            if !user_fns.iter().any(|u| u.fn_id == d.fn_id) {
                user_fns.push(d);
            }
        }
    }
    user_fns.extend(handlers);
    Ok(())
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
/// facts (LC1 typed,
/// LC10 raise facts, real variant facts; binder names not threaded, matching
/// the actor path). `MA3c-2a`: the body types with the actor's state-field
/// seeds and lowers with the armed state facts — a bare state-field read is
/// a word `Load` off the current-arena cell's region (the same region
/// `Supervisor::run` adopts before dispatching), a `with mut` the matching
/// `Store`.
fn lower_behavior_floor(
    module: (
        &ck_load::LoadedFile,
        &ck_hir::ModuleScope,
        &ck_resolve::ResolvedModule,
        &ck_syntax::SyntaxNode,
    ),
    state: (&super::state::StateLayout, &[(ck_span::Span, Ty)]),
    parts: &EmitParts<'_>,
    interner: &mut Interner,
) -> Result<Body, CompileError> {
    let (f, scope, resolved, body_node) = module;
    let (layout, seeds) = state;
    let resolved_body = resolved
        .slot_bodies
        .get(&body_node.span)
        .ok_or_else(|| CompileError::Codegen("ckc: actor `spawn` has no resolved body".into()))?;
    let hir = ck_resolve::lower_body(body_node, resolved_body, &f.src, interner);
    let types = typecheck::slot_body_types(
        &hir,
        body_node,
        resolved_body,
        seeds,
        parts.tables,
        &f.src,
        scope,
        interner,
    );
    let state_facts =
        super::state::state_facts_for(layout, resolved_body, ck_lower::StateRegion::Cell);
    let raise_facts = super::raise::build_raise_facts(
        interner,
        &parts.tables.field_types,
        resolved,
        &parts.analysis.may_raise,
    );
    let variant_facts = super::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        &hir,
        interner,
        &parts.tables.payload_types,
    );
    let record_layouts = super::record_abi::build_abi_layouts(interner, parts.tables);
    // Operators B2 / debt #35: arm the resolved-method table so an
    // operator (now a `MethodCall`) / trait call in this body rewrites to
    // its `(ImplId, method) → FnId` `Call`, as the main path does.
    let method_impls =
        crate::compile::mono::method_impls_for_body(&hir, &types, interner, parts.tables);
    ck_lower::lower_body_full(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        &record_layouts,
        (interner.string_id(), interner.empty_string_id()),
        &ck_lower::GenericStamps::default(),
        &method_impls,
        &raise_facts,
        parts.seam.arena,
        parts.seam.supervisor,
        parts.seam.test,
        parts.seam.loops,
        &state_facts,
        parts.seam.scheduler,
    )
    .map_err(|e| super::lowering_failed(&e))
}

/// An empty behavior Floor body (just a `Return`) for an actor with no
/// `spawn` slot — the trivial lifecycle's behavior. Spanned to `span` (the
/// projection invariant: synthesized nodes inherit real source spans).
fn empty_behavior_body(span: Span) -> Body {
    let mut b = BodyBuilder::new(span);
    let entry = b.entry();
    b.terminate(entry, Terminator::Return(None));
    b.finish()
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
