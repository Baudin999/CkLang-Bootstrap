//! The `fn main` run-entry emit — the FS1/FS2/FS3 staged-link path, split out of
//! [`super`] (the compile root) to keep it under the file-LoC cap (R3).
//!
//! A `fn main` chooses its link mode by what its body — through its whole
//! reachable call chain — lowers to (`stdlib.md` §8): freestanding iff every
//! reachable intrinsic leaf is a syscall leaf, else the libc + `ck_rt` link. The
//! emit path is **shared** across modes (the FS3 thin fork): `main`'s Floor IR,
//! its compile-time dispatch, and all its user fns (same-module callees + the
//! dispatched CkLang providers like `StdoutLog::info`) are built once, then handed
//! to either the freestanding or the libc entry emit. Only the entry wrapper
//! (`ck_entry` vs `main`) and the link differ.

use ck_codegen::{MemTypes, OpDispatch, ScalarKind, UserFn, VariantTags};
use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::floor_ir::{self, ExprKind};
use ck_resolve::{ResolvedModule, lower_body, resolve_module_bodies};
use ck_types::{Primitive, Ty};

use crate::config::EnvConfig;
use crate::link::LinkMode;
use crate::user_fns::LoweredUserFn;

use super::maps::build_variant_facts;
use super::{
    ClosureAnalysis, CompileError, Tables, build_variant_tags, find_fn_main, lowering_failed,
    resolve_dispatch, typecheck, user_fn_refs,
};

/// Try to emit `f`'s `fn main` (if it declares one) as the run entry. `Ok(None)`
/// means this file has no `fn main`; `Ok(Some((bytes, mode)))` is the emitted
/// object + its link mode; `Err` is a real failure (an un-bodied `main`, a
/// resolution error, a codegen error).
///
/// Resolves `main`'s body to Floor IR, discovers its same-module user-fn callees,
/// binds compile-time dispatch (each interface op → its provider `fn`), lowers the
/// dispatched CkLang provider fns cross-module (FS3), then delegates the link-mode
/// choice + emit to [`emit_by_link_mode`].
pub(super) fn try_emit_fn_main<'a>(
    f: &'a LoadedFile,
    loaded: &'a LoadedProject,
    analysis: &'a ClosureAnalysis,
    config: &EnvConfig,
    tables: &Tables,
    interner: &mut Interner,
) -> Result<Option<(Vec<u8>, LinkMode)>, CompileError> {
    // FS5-Arena: a closure that declares the CkLang `Arena::{alloc, install}`
    // (the live stdlib) arms the pass's alloc retarget — the `stdlib_old`
    // closures stay inert and lower bit-identically.
    let wiring = super::arena::arena_wiring(analysis, interner);
    let arena_facts = wiring.map_or_else(ck_lower::ArenaFacts::new, |w| {
        ck_lower::ArenaFacts::armed(w.alloc)
    });
    let mut mono = super::mono::MonoTable::new();
    let Some((scope, resolved, floor, pending)) =
        resolve_fn_main(f, analysis, tables, interner, &mut mono, arena_facts)?
    else {
        return Ok(None);
    };

    // S1: discover + lower the transitive same-module user-fn callees `main`
    // reaches — including the LC6 stamps `main`'s own body instantiated
    // (`pending`, sharing the compile-wide `mono` registry). Compile-time DI
    // over `main` + those callees binds each interface op (`Log::info`) to its
    // provider `fn` (`StdoutLog::info`).
    let main_user_fns = crate::user_fns::discover_main_user_fns(
        f,
        scope,
        &resolved,
        &analysis.intrinsics,
        tables,
        &floor,
        interner,
        (&mut mono, pending),
        arena_facts,
    )?;
    let label = f.path.display().to_string();
    let dispatch = resolve_dispatch(
        &floor,
        &main_user_fns,
        &analysis.providers,
        config,
        interner,
        &label,
        analysis.asserts,
    )?;
    let (mem_types, provider_fns, arena_fns, install) = lower_support_fns(
        (f, scope, &floor, &main_user_fns),
        &dispatch,
        wiring,
        loaded,
        analysis,
        tables,
        interner,
        arena_facts,
    )?;

    let mut all_user_fns = user_fn_refs(&main_user_fns);
    all_user_fns.extend(user_fn_refs(&provider_fns));
    all_user_fns.extend(user_fn_refs(&arena_fns));
    let variants = build_variant_tags(interner);

    // FS4: whether `main` returns an `Int` (its body value becomes the exit code).
    let main_returns_int = main_returns_int(scope, tables, interner);

    emit_by_link_mode(
        &floor,
        &f.src,
        analysis,
        (&dispatch, &all_user_fns, &variants, &mem_types),
        main_returns_int,
        install,
    )
    .map(Some)
}

/// What one `fn main` compile lowers BESIDE `main` + its same-module callees:
/// the FS4 turbofish width map, the FS3 dispatched CkLang provider fns, the
/// FS5 arena-unit fns, and the entry's install fn (when the program allocates).
type SupportFns<'a> = (
    MemTypes,
    Vec<LoweredUserFn<'a>>,
    Vec<LoweredUserFn<'a>>,
    Option<FnId>,
);

/// Lower the support tiers around an already-lowered `main` (the
/// `try_emit_fn_main` split under the R4 cap; `entry` is the file/scope/
/// floor/user-fn context that stage produced):
///
/// - **FS4** — settle each `Memory::{load,store,handle_at,size_of}::<T>`
///   call's `T` (the turbofish) into the codegen width map, over `main`'s
///   body and every same-module user fn; read off each fn's OWN module CST
///   at the callee span (the cross-module lowerings merge their modules'
///   entries into the same span-keyed map).
/// - **FS3** — lower each dispatched **CkLang** provider fn (e.g.
///   `StdoutLog::info`, body `Sys::write(1, msg)`) as a user fn —
///   cross-module, over the syscall leaf. Empty on the libc/`stdlib_old`
///   path (its providers are still `= intrinsic`).
/// - **FS5-Arena** — when the lowered program allocates, lower the CkLang
///   arena unit + hand back the entry's install fn ([`lower_arena_unit`]).
#[allow(clippy::too_many_arguments)] // the try_emit_fn_main split under the R4 cap: the entry context bundle plus the shared lowering inputs.
fn lower_support_fns<'a>(
    entry: (
        &LoadedFile,
        &ModuleScope,
        &floor_ir::Body,
        &[LoweredUserFn<'_>],
    ),
    dispatch: &OpDispatch,
    wiring: Option<super::arena::ArenaWiring>,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    arena_facts: ck_lower::ArenaFacts,
) -> Result<SupportFns<'a>, CompileError> {
    let (f, scope, floor, main_user_fns) = entry;
    let mut mem_types = MemTypes::new();
    let mem_bodies: Vec<&floor_ir::Body> = std::iter::once(floor)
        .chain(main_user_fns.iter().map(|u| &u.body))
        .collect();
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        &mem_bodies,
        interner,
        &mut mem_types,
    );
    let mut provider_fns = lower_dispatched_providers(
        dispatch,
        loaded,
        analysis,
        tables,
        interner,
        arena_facts,
        &mut mem_types,
    )?;
    // FS6: `main` (or a same-module user fn) can call a **cross-module** fn by
    // qualified path — `Meta::crashed(…)`, the meta floor. Same-module discovery
    // skips such a callee, so lower it here through the SAME cross-module fixpoint
    // the dispatched providers ride ([`cross_module_callees`] excludes the already
    // lowered same-module / provider / arena-wiring fns to avoid double-lowering).
    let cross = cross_module_callees(
        floor,
        main_user_fns,
        &provider_fns,
        (&analysis.intrinsics, wiring),
    );
    let mut direct_fns = lower_cross_module_fns(
        cross,
        loaded,
        analysis,
        tables,
        interner,
        arena_facts,
        &mut mem_types,
    )?;
    provider_fns.append(&mut direct_fns);
    let (install, arena_fns) = lower_arena_unit(
        wiring,
        (floor, main_user_fns, &provider_fns),
        loaded,
        analysis,
        tables,
        interner,
        (arena_facts, &mut mem_types),
    )?;
    Ok((mem_types, provider_fns, arena_fns, install))
}

/// FS5-Arena: when any lowered body allocates (a retargeted
/// `Call(Arena::alloc)` reference in `bodies` = the entry floor + the
/// same-module user fns + the dispatched providers), lower the CkLang arena
/// unit itself — cross-module, like a provider — returning the entry's
/// install fn beside the lowered fns. A program that never allocates lowers
/// nothing extra (byte-identical binaries). `fs5` is the (arena facts,
/// mem-type sink) pair.
#[allow(clippy::too_many_arguments)] // the try_emit_fn_main split under the R4 cap: the wiring, the three lowered-body groups, and the shared lowering context.
fn lower_arena_unit<'a>(
    wiring: Option<super::arena::ArenaWiring>,
    bodies: (&floor_ir::Body, &[LoweredUserFn<'_>], &[LoweredUserFn<'_>]),
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    fs5: (ck_lower::ArenaFacts, &mut MemTypes),
) -> Result<(Option<FnId>, Vec<LoweredUserFn<'a>>), CompileError> {
    let (floor, main_user_fns, provider_fns) = bodies;
    let (arena_facts, mem_types) = fs5;
    let wiring = wiring.filter(|w| {
        std::iter::once(floor)
            .chain(main_user_fns.iter().map(|u| &u.body))
            .chain(provider_fns.iter().map(|u| &u.body))
            .any(|b| body_references_fn(b, w.alloc))
    });
    let arena_fns = match wiring {
        Some(w) => lower_cross_module_fns(
            [w.alloc, w.install].into_iter().collect(),
            loaded,
            analysis,
            tables,
            interner,
            arena_facts,
            mem_types,
        )?,
        None => Vec::new(),
    };
    Ok((wiring.map(|w| w.install), arena_fns))
}

/// The **cross-module** direct `fn` callees of the entry (the `fn main` floor +
/// its same-module user fns + the dispatched providers) — every non-intrinsic
/// `Item(Fn)` callee that is NOT one of the already-lowered same-module /
/// provider fns. Same-module callees are already lowered (they appear in
/// `main_user_fns`); providers are already lowered; the remainder are the
/// cross-module direct calls (`Meta::crashed`) [`lower_cross_module_fns`] then
/// locates in whatever closure module holds them (a callee found in no module
/// simply drops, as in the provider fixpoint).
fn cross_module_callees(
    floor: &floor_ir::Body,
    main_user_fns: &[LoweredUserFn<'_>],
    provider_fns: &[LoweredUserFn<'_>],
    excl: (
        &ck_codegen::IntrinsicTargets,
        Option<super::arena::ArenaWiring>,
    ),
) -> std::collections::HashSet<FnId> {
    let (intrinsics, wiring) = excl;
    let mut already: std::collections::HashSet<FnId> = main_user_fns
        .iter()
        .map(|u| u.fn_id)
        .chain(provider_fns.iter().map(|u| u.fn_id))
        .collect();
    if let Some(w) = wiring {
        already.insert(w.alloc);
        already.insert(w.install);
    }
    std::iter::once(floor)
        .chain(main_user_fns.iter().map(|u| &u.body))
        .chain(provider_fns.iter().map(|u| &u.body))
        .flat_map(|b| crate::user_fns::user_callees(b, intrinsics))
        .filter(|c| !already.contains(c))
        .collect()
}

/// Whether `body` references the fn `target` — the FS5 "does this program
/// allocate?" probe (an armed allocation is a `Ref` to `Arena::alloc`).
fn body_references_fn(body: &floor_ir::Body, target: FnId) -> bool {
    body.iter().any(|e| {
        matches!(e.kind, ExprKind::Ref(floor_ir::Resolution::Item(ItemRef::Fn(id))) if id == target)
    })
}

/// Whether `main` is declared `-> Int` (FS4): its body's computed value becomes
/// the process exit code, so a `-> Int` `fn main` emits its body as a value and
/// returns it rather than exiting `0`. Read off the project-global signature
/// table (LC1 — no per-module re-lift).
fn main_returns_int(scope: &ModuleScope, tables: &Tables, interner: &mut Interner) -> bool {
    let main_sym = interner.intern("main");
    let Some(ItemRef::Fn(fn_id)) = scope.lookup(main_sym).map(|e| e.item) else {
        return false;
    };
    tables
        .signatures
        .fn_signature(fn_id)
        .is_some_and(|s| matches!(s.ret, Ty::Primitive(Primitive::Int | Primitive::I64)))
}

/// Merge the FS4 turbofish type-width entries of `bodies` (fns of ONE module,
/// whose CST is `tree`) into `mem` ([`MemTypes`]): for every `Call` whose
/// callee carries a turbofish, read + lift `T` off the module CST at the
/// callee's span and record its scalar kind, keyed by that span (spans are
/// file-keyed, so per-module merges never collide). A non-turbofished call
/// (`os_acquire`/`os_release`/a user call) contributes nothing; a turbofished
/// non-`Memory` call would too (harmless — codegen only reads the map for the
/// machine-op leaves). `ck_lower` stays free of `ck_types`: the driver resolves
/// `T` here and hands the widths down.
fn collect_mem_types(
    tree: &ck_syntax::SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    bodies: &[&floor_ir::Body],
    interner: &mut Interner,
    mem: &mut MemTypes,
) {
    for body in bodies {
        for expr in body.iter() {
            let ExprKind::Call { callee, .. } = &expr.kind else {
                continue;
            };
            let callee_span = body.expr(*callee).span;
            let Some(ty) =
                ck_types::read_call_turbofish_type(tree, callee_span, src, scope, interner)
            else {
                continue;
            };
            if let Some(kind) = scalar_kind_of(&ty) {
                mem.insert(callee_span, kind);
            }
        }
    }
}

/// Map a turbofish `T` to its codegen [`ScalarKind`] (the FS4 width/Cranelift-type
/// carrier). `Int`/`I64` → `Int`, `String` → `Str`, a nominal (a lowered variant)
/// → `Variant`; any other shape contributes no entry.
fn scalar_kind_of(ty: &Ty) -> Option<ScalarKind> {
    match ty {
        Ty::Primitive(Primitive::Int | Primitive::I64) => Some(ScalarKind::Int),
        Ty::String | Ty::EmptyString => Some(ScalarKind::Str),
        Ty::Nominal { .. } => Some(ScalarKind::Variant),
        _ => None,
    }
}

/// What [`resolve_fn_main`] hands back for a file that declares `fn main`:
/// the module's scope, its resolved bodies, the lowered typed Floor IR of
/// `main`, and the LC6 stamps `main`'s own generic calls minted (the
/// discovery worklist's seed).
type ResolvedMain<'a> = (
    &'a ModuleScope,
    ResolvedModule,
    floor_ir::Body,
    Vec<super::mono::PendingStamp>,
);

/// Locate `f`'s `fn main` and resolve its body to Floor IR. `Ok(None)` if `f`
/// declares no `fn main` (or its module / scope / `main` binding is absent); `Err`
/// for an un-bodied or un-resolved `main`. Returns the module's scope, its
/// resolved bodies (owned — the caller reuses them for user-fn discovery), the
/// lowered `main` body, and the LC6 stamps `main`'s own generic calls minted
/// (the discovery worklist's seed).
fn resolve_fn_main<'a>(
    f: &'a LoadedFile,
    analysis: &'a ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    mono: &mut super::mono::MonoTable,
    arena_facts: ck_lower::ArenaFacts,
) -> Result<Option<ResolvedMain<'a>>, CompileError> {
    let Some(fn_decl) = find_fn_main(&f.tree, &f.src) else {
        return Ok(None);
    };
    let Some(module_id) = f
        .module_name()
        .and_then(|name| analysis.linked.modules.module(interner.intern(name)))
    else {
        return Ok(None);
    };
    let Some(scope) = analysis.linked.modules.scope(module_id) else {
        return Ok(None);
    };
    let main_sym = interner.intern("main");
    let Some(ItemRef::Fn(fn_id)) = scope.lookup(main_sym).map(|e| e.item) else {
        return Ok(None);
    };
    let resolved = resolve_module_bodies(
        &f.tree,
        &f.src,
        scope,
        &analysis.linked.modules,
        &analysis.effects,
        interner,
    );
    let body_idx = *resolved
        .bodies_by_fn
        .get(&fn_id)
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no resolved body".to_owned()))?;
    let body_node = fn_decl
        .body()
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no body".to_owned()))?;
    let (floor, pending) = lower_main_floor(
        f,
        (fn_decl, body_node, fn_id),
        (scope, &resolved, body_idx),
        analysis,
        tables,
        interner,
        (mono, arena_facts),
    )?;
    Ok(Some((scope, resolved, floor, pending)))
}

/// Lower `main`'s HIR body to typed Floor IR (LC1) with its variant facts
/// (LC2/LC5) and its LC6 monomorphization stamps: each manifest generic
/// instantiation in the body mints a stamp the pass retargets the callee to;
/// the minted stamps are returned as the discovery worklist's seed.
#[allow(clippy::too_many_arguments)] // the split of `resolve_fn_main` under the R4 cap: the file, the (decl, body, id) triple, the (scope, resolved-body) pair, the closure analysis, the tables, the interner, and the (LC6 registry, FS5 arena facts) pair.
fn lower_main_floor(
    f: &LoadedFile,
    main: (ck_syntax::FnDecl<'_>, &ck_syntax::SyntaxNode, FnId),
    scope_module: (&ModuleScope, &ResolvedModule, usize),
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    stamping: (&mut super::mono::MonoTable, ck_lower::ArenaFacts),
) -> Result<(floor_ir::Body, Vec<super::mono::PendingStamp>), CompileError> {
    let (fn_decl, body_node, fn_id) = main;
    let (scope, resolved, body_idx) = scope_module;
    let (mono, arena_facts) = stamping;
    let resolved_body = &resolved.bodies[body_idx];
    let hir = lower_body(body_node, resolved_body, &f.src, interner);
    // LC1: lower with `main`'s real `TypeckResults`, re-checked against the
    // project-global tables for this exact HIR body (the whole-closure gate
    // already surfaced any diagnostic). The binder names let a record
    // destructure `let Point { x, y } = r` lower to field-name → local
    // `FieldBind`s (R2c) — `ck_lower` has no interner.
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
    let local_names = super::local_binder_names(resolved_body);
    // LC6: enumerate `main`'s own generic call sites — each manifest
    // instantiation mints a stamp the pass retargets the callee to; the
    // minted stamps seed the discovery worklist.
    let mut pending = Vec::new();
    let stamps = super::mono::stamps_for_body(
        &hir,
        &types,
        &analysis.intrinsics,
        interner,
        mono,
        &mut pending,
        None,
    )?;
    // LC2/LC5: the pass consumes the variant fact table (built from the HIR
    // before lowering) — arm tags, the per-union mixed repr rule, and the
    // tagged-record layouts.
    let variant_facts = build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        &hir,
        interner,
        &tables.payload_types,
    );
    // LC10 raise facts — inert when the module never raises.
    let raise_facts = super::raise::build_raise_facts(interner, &tables.field_types, resolved);
    let floor = ck_lower::lower_body_full(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &local_names,
        &variant_facts,
        &stamps,
        &raise_facts,
        arena_facts,
    )
    .map_err(|e| lowering_failed(&e))?;
    Ok((floor, pending))
}

/// Choose the link mode and emit the entry object (`stdlib.md` §8): freestanding
/// iff every reachable intrinsic leaf is a syscall leaf — none a `ck_rt` symbol.
/// Both branches share `floor`, `dispatch`, and `user_fns`; only the entry wrapper
/// (`ck_entry` vs `main`) and the returned [`LinkMode`] differ (the FS3 thin
/// fork). `parts` bundles the three codegen maps so the arg list stays readable;
/// `arena_install` is the FS5 install fn the freestanding entry calls first
/// (`Some` iff the program allocates — the libc branch never installs: it keeps
/// `ck_rt_alloc` until FS8).
fn emit_by_link_mode(
    floor: &floor_ir::Body,
    src: &str,
    analysis: &ClosureAnalysis,
    parts: (&OpDispatch, &[UserFn<'_>], &VariantTags, &MemTypes),
    main_returns_int: bool,
    arena_install: Option<FnId>,
) -> Result<(Vec<u8>, LinkMode), CompileError> {
    let (dispatch, user_fns, variants, mem_types) = parts;
    if ck_codegen::fn_main_is_freestanding(floor, user_fns, dispatch, &analysis.intrinsics) {
        let bytes = ck_codegen::emit_fn_main_object_freestanding(
            floor,
            src,
            &analysis.intrinsics,
            dispatch,
            user_fns,
            analysis.asserts,
            variants,
            mem_types,
            main_returns_int,
            arena_install,
        )
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))?;
        return Ok((bytes, LinkMode::Freestanding));
    }
    ck_codegen::emit_fn_main_object(
        floor,
        src,
        &analysis.intrinsics,
        dispatch,
        user_fns,
        analysis.asserts,
        variants,
        mem_types,
    )
    .map(|bytes| (bytes, LinkMode::LibcFloor))
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// Lower each **dispatched CkLang provider fn** as a codegen user fn (FS3): an
/// interface op (`Log::info`) dispatches to a provider `fn` (`StdoutLog::info`)
/// whose body is now real CkLang over a syscall leaf, so it must be emitted like
/// any user fn — not routed to a floor symbol. The provider lives in the stdlib
/// closure, not the app module, so this is cross-module: it locates each target
/// `FnId`'s declaration in whatever closure module holds it, resolves that
/// module's bodies, and lowers the body. Transitive `Item(Fn)` callees are lowered
/// too (a bounded fixpoint over `done`). Providers still bodied `= intrinsic` (the
/// `stdlib_old` libc path) are filtered out — dispatch routes them straight to
/// their `ck_rt` symbol, so there is nothing to lower. A provider fn outside the
/// codegen frame surfaces at emit (a backend error), not here.
fn lower_dispatched_providers<'a>(
    dispatch: &OpDispatch,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    arena_facts: ck_lower::ArenaFacts,
    mem_types: &mut MemTypes,
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let targets: std::collections::HashSet<FnId> = dispatch
        .provider_fns()
        .into_iter()
        .filter(|fn_id| !analysis.intrinsics.contains(*fn_id))
        .collect();
    lower_cross_module_fns(
        targets,
        loaded,
        analysis,
        tables,
        interner,
        arena_facts,
        mem_types,
    )
}

/// Lower an arbitrary cross-module target set as codegen user fns — the FS3
/// provider fixpoint, generalized so FS5-Arena's `Arena::{alloc, install}`
/// lower through the SAME machinery: locate each target `FnId`'s declaration
/// in whatever closure module holds it, resolve that module's bodies, lower
/// the body, and queue its transitive `Item(Fn)` callees (a bounded fixpoint
/// over `done`). Each module's `Memory` turbofish widths merge into
/// `mem_types` (the FS4 map is span-keyed, so per-module entries compose).
#[allow(clippy::too_many_arguments)] // the FS3 fixpoint's inputs grew the FS5 (arena facts, mem-type sink) pair; the accumulators already ride a tuple.
fn lower_cross_module_fns<'a>(
    mut targets: std::collections::HashSet<FnId>,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    arena_facts: ck_lower::ArenaFacts,
    mem_types: &mut MemTypes,
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let mut done: std::collections::HashSet<FnId> = std::collections::HashSet::new();
    let mut out: Vec<LoweredUserFn<'a>> = Vec::new();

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
                arena_facts,
                mem_types,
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
#[allow(clippy::too_many_arguments)] // the FS3 per-module fixpoint step grew the FS5 (arena facts, mem-type sink) pair; the accumulators already ride a tuple.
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
    arena_facts: ck_lower::ArenaFacts,
    mem_types: &mut MemTypes,
) -> Result<(), CompileError> {
    let (done, next, out) = acc;
    let Some(module_id) = f
        .module_name()
        .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
    else {
        return Ok(());
    };
    let Some(scope) = analysis.linked.modules.scope(module_id) else {
        return Ok(());
    };
    let decls = crate::user_fns::fn_decls_by_id(&f.tree, &f.src, scope, interner);
    let here: Vec<FnId> = targets
        .iter()
        .copied()
        .filter(|t| decls.contains_key(t))
        .collect();
    if here.is_empty() {
        return Ok(());
    }
    let resolved = resolve_module_bodies(
        &f.tree,
        &f.src,
        scope,
        &analysis.linked.modules,
        &analysis.effects,
        interner,
    );
    // LC10: this module's raise facts (inert for a module that never raises).
    let raise_facts = super::raise::build_raise_facts(interner, &tables.field_types, &resolved);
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
            (&raise_facts, arena_facts),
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
/// the (module raise facts, arena facts) pair — `Arena::alloc`'s OOM
/// `Panic::raise` desugars through the former (FS5-Arena); the variant-fact
/// table stays empty as before LC2 (a stdlib body's bare-`Bool` `match`
/// needs none; a variant `match` would fail honestly).
#[allow(clippy::too_many_arguments)] // the FS3 per-fn lowering grew the FS5 facts pair, already bundled.
fn lower_provider_fn<'a>(
    f: &'a LoadedFile,
    fn_decl: ck_syntax::FnDecl<'_>,
    fn_id: FnId,
    resolved_body: &ck_resolve::ResolvedBody,
    tables: &Tables,
    scope: &ModuleScope,
    interner: &mut Interner,
    facts: (&ck_lower::RaiseFacts, ck_lower::ArenaFacts),
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
    let (raise_facts, arena_facts) = facts;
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
    let body = ck_lower::lower_body_full(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &ck_lower::VariantFacts::default(),
        &ck_lower::GenericStamps::default(),
        raise_facts,
        arena_facts,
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
