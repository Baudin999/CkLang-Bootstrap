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
    let mut mono = super::mono::MonoTable::new();
    let Some((scope, resolved, floor, pending)) =
        resolve_fn_main(f, analysis, tables, interner, &mut mono)?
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
    // FS3: lower each dispatched **CkLang** provider fn (e.g. `StdoutLog::info`,
    // body `Sys::write(1, msg)`) as a user fn — cross-module, over the syscall
    // leaf. Empty on the libc/`stdlib_old` path (its providers are still
    // `= intrinsic`, routed straight to their `ck_rt` symbol).
    let provider_fns = lower_dispatched_providers(&dispatch, loaded, analysis, tables, interner)?;

    let mut all_user_fns = user_fn_refs(&main_user_fns);
    all_user_fns.extend(user_fn_refs(&provider_fns));
    let variants = build_variant_tags(interner);

    // FS4: whether `main` returns an `Int` (its body value becomes the exit code).
    let main_returns_int = main_returns_int(scope, tables, interner);

    // FS4: settle each `Memory::{load,store,handle_at,size_of}::<T>` call's `T`
    // (the turbofish) into the codegen width map — over `main`'s body and every
    // same-module user fn it reaches (`roundtrip`). The turbofish is read off the
    // module CST (`f.tree`) at each Memory call's callee span. (The R2d match-arm
    // tag map moved into the lowering pass at LC2 — built pre-lowering per body,
    // see `resolve_fn_main` / `collect_user_fns`.)
    let mem_bodies: Vec<&floor_ir::Body> = std::iter::once(&floor)
        .chain(main_user_fns.iter().map(|u| &u.body))
        .collect();
    let mem_types = build_mem_types(&f.tree, &f.src, scope, &mem_bodies, interner);

    emit_by_link_mode(
        &floor,
        &f.src,
        analysis,
        (&dispatch, &all_user_fns, &variants, &mem_types),
        main_returns_int,
    )
    .map(Some)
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

/// Build the FS4 turbofish type-width map ([`MemTypes`]) over `bodies` (the entry
/// `main` plus its same-module user fns): for every `Call` whose callee carries a
/// turbofish, read + lift `T` off the module CST at the callee's span and record
/// its scalar kind, keyed by that span. A non-turbofished call
/// (`os_acquire`/`os_release`/a user call) contributes nothing; a turbofished
/// non-`Memory` call would too (harmless — codegen only reads the map for the
/// machine-op leaves). `ck_lower` stays free of `ck_types`: the driver resolves
/// `T` here and hands the widths down.
fn build_mem_types(
    tree: &ck_syntax::SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    bodies: &[&floor_ir::Body],
    interner: &mut Interner,
) -> MemTypes {
    let mut mem = MemTypes::new();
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
    mem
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
        mono,
    )?;
    Ok(Some((scope, resolved, floor, pending)))
}

/// Lower `main`'s HIR body to typed Floor IR (LC1) with its variant facts
/// (LC2/LC5) and its LC6 monomorphization stamps: each manifest generic
/// instantiation in the body mints a stamp the pass retargets the callee to;
/// the minted stamps are returned as the discovery worklist's seed.
#[allow(clippy::too_many_arguments)] // the split of `resolve_fn_main` under the R4 cap: the file, the (decl, body, id) triple, the (scope, resolved-body) pair, the closure analysis, the tables, the interner, and the LC6 registry.
fn lower_main_floor(
    f: &LoadedFile,
    main: (ck_syntax::FnDecl<'_>, &ck_syntax::SyntaxNode, FnId),
    scope_module: (&ModuleScope, &ResolvedModule, usize),
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    mono: &mut super::mono::MonoTable,
) -> Result<(floor_ir::Body, Vec<super::mono::PendingStamp>), CompileError> {
    let (fn_decl, body_node, fn_id) = main;
    let (scope, resolved, body_idx) = scope_module;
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
    )
    .map_err(|e| lowering_failed(&e))?;
    Ok((floor, pending))
}

/// Choose the link mode and emit the entry object (`stdlib.md` §8): freestanding
/// iff every reachable intrinsic leaf is a syscall leaf — none a `ck_rt` symbol.
/// Both branches share `floor`, `dispatch`, and `user_fns`; only the entry wrapper
/// (`ck_entry` vs `main`) and the returned [`LinkMode`] differ (the FS3 thin
/// fork). `parts` bundles the three codegen maps so the arg list stays readable.
fn emit_by_link_mode(
    floor: &floor_ir::Body,
    src: &str,
    analysis: &ClosureAnalysis,
    parts: (&OpDispatch, &[UserFn<'_>], &VariantTags, &MemTypes),
    main_returns_int: bool,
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
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let mut targets: std::collections::HashSet<FnId> = dispatch
        .provider_fns()
        .into_iter()
        .filter(|fn_id| !analysis.intrinsics.contains(*fn_id))
        .collect();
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
    for t in here {
        if !done.insert(t) {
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
        )?
        else {
            continue;
        };
        for c in crate::user_fns::user_callees(&lowered.body, &analysis.intrinsics) {
            if !done.contains(&c) {
                next.insert(c);
            }
        }
        out.push(lowered);
    }
    Ok(())
}

/// Lower one dispatched provider fn's body to an owned [`LoweredUserFn`] —
/// **typed** (LC1: its `TypeckResults` re-checked against the project-global
/// `tables` for this exact HIR body; a stdlib body's diagnostics reconcile
/// against the stdlib's own `trap.md`, so the re-check surfaces nothing new).
/// `Ok(None)` for a bodiless decl (already diagnosed upstream). Providers
/// lower with an empty match-arm tag map, as before LC2 (a stdlib provider
/// body has no bare-variant `match` yet — one would fail honestly).
fn lower_provider_fn<'a>(
    f: &'a LoadedFile,
    fn_decl: ck_syntax::FnDecl<'_>,
    fn_id: FnId,
    resolved_body: &ck_resolve::ResolvedBody,
    tables: &Tables,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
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
    let body = ck_lower::lower_body(&hir, &types, &f.src).map_err(|e| lowering_failed(&e))?;
    Ok(Some(LoweredUserFn {
        fn_id,
        body,
        params,
        ret,
        src: &f.src,
        param_base: 0,
    }))
}
