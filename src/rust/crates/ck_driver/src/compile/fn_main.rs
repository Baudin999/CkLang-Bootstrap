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

use ck_hir::{FnId, Interner, ItemRef, ModuleId, ModuleScope};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::codegen::{OpDispatch, UserFn, VariantTags};
use ck_lower::floor_ir;
use ck_resolve::{ResolvedModule, lower_body, resolve_module_bodies};
use ck_types::{ParsedModule, TypeckResults, lift_signatures};

use crate::config::EnvConfig;
use crate::link::LinkMode;
use crate::user_fns::LoweredUserFn;

use super::{
    ClosureAnalysis, CompileError, build_variant_tags, find_fn_main, resolve_dispatch, user_fn_refs,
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
    interner: &mut Interner,
) -> Result<Option<(Vec<u8>, LinkMode)>, CompileError> {
    let Some((module_id, scope, resolved, floor)) = resolve_fn_main(f, analysis, interner)? else {
        return Ok(None);
    };

    // S1: discover + lower the transitive same-module user-fn callees `main`
    // reaches. Compile-time DI over `main` + those callees binds each interface
    // op (`Log::info`) to its provider `fn` (`StdoutLog::info`).
    let main_user_fns = crate::user_fns::discover_main_user_fns(
        f,
        module_id,
        scope,
        &resolved,
        &analysis.linked,
        &analysis.intrinsics,
        &floor,
        interner,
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
    let provider_fns = lower_dispatched_providers(&dispatch, loaded, analysis, interner);

    let mut all_user_fns = user_fn_refs(&main_user_fns);
    all_user_fns.extend(user_fn_refs(&provider_fns));
    let variants = build_variant_tags(interner);
    emit_by_link_mode(
        &floor,
        &f.src,
        analysis,
        (&dispatch, &all_user_fns, &variants),
    )
    .map(Some)
}

/// Locate `f`'s `fn main` and resolve its body to Floor IR. `Ok(None)` if `f`
/// declares no `fn main` (or its module / scope / `main` binding is absent); `Err`
/// for an un-bodied or un-resolved `main`. Returns the module id, its scope, the
/// module's resolved bodies (owned — the caller reuses them for user-fn discovery),
/// and the lowered `main` body.
fn resolve_fn_main<'a>(
    f: &'a LoadedFile,
    analysis: &'a ClosureAnalysis,
    interner: &mut Interner,
) -> Result<Option<(ModuleId, &'a ModuleScope, ResolvedModule, floor_ir::Body)>, CompileError> {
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
    let hir = lower_body(body_node, &resolved.bodies[body_idx], &f.src, interner);
    // Codegen reads only spans + resolutions for this slice (literal bytes,
    // intrinsic identity), so the floor type side-table is empty here; the
    // whole-closure type-check ran already (`typecheck_app_closure`).
    let floor = ck_lower::lower_body(&hir, &TypeckResults::default());
    Ok(Some((module_id, scope, resolved, floor)))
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
    parts: (&OpDispatch, &[UserFn<'_>], &VariantTags),
) -> Result<(Vec<u8>, LinkMode), CompileError> {
    let (dispatch, user_fns, variants) = parts;
    if ck_lower::codegen::fn_main_is_freestanding(floor, user_fns, dispatch, &analysis.intrinsics) {
        let bytes = ck_lower::codegen::emit_fn_main_object_freestanding(
            floor,
            src,
            &analysis.intrinsics,
            dispatch,
            user_fns,
            analysis.asserts,
            variants,
        )
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))?;
        return Ok((bytes, LinkMode::Freestanding));
    }
    ck_lower::codegen::emit_fn_main_object(
        floor,
        src,
        &analysis.intrinsics,
        dispatch,
        user_fns,
        analysis.asserts,
        variants,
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
    interner: &mut Interner,
) -> Vec<LoweredUserFn<'a>> {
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
                interner,
                (&mut done, &mut next, &mut out),
            );
        }
        // Only carry forward callees not yet lowered; targets never found in any
        // module (a cross-dependency gap) drop out — guaranteeing termination.
        targets = next.into_iter().filter(|t| !done.contains(t)).collect();
    }
    out
}

/// Lower the subset of `targets` declared in one closure module `f`: resolve the
/// module's bodies + signatures once, then lower each target fn's body (recording
/// it into `out`, marking it `done`, and queuing its `Item(Fn)` callees in `next`).
/// A module holding none of the targets is a cheap early return. `acc` is
/// `(done, next, out)` — the fixpoint's shared accumulators.
fn lower_module_targets<'a>(
    f: &'a LoadedFile,
    targets: &std::collections::HashSet<FnId>,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    acc: (
        &mut std::collections::HashSet<FnId>,
        &mut std::collections::HashSet<FnId>,
        &mut Vec<LoweredUserFn<'a>>,
    ),
) {
    let (done, next, out) = acc;
    let Some(module_id) = f
        .module_name()
        .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
    else {
        return;
    };
    let Some(scope) = analysis.linked.modules.scope(module_id) else {
        return;
    };
    let decls = crate::user_fns::fn_decls_by_id(&f.tree, &f.src, scope, interner);
    let here: Vec<FnId> = targets
        .iter()
        .copied()
        .filter(|t| decls.contains_key(t))
        .collect();
    if here.is_empty() {
        return;
    }
    let resolved = resolve_module_bodies(
        &f.tree,
        &f.src,
        scope,
        &analysis.linked.modules,
        &analysis.effects,
        interner,
    );
    let signatures = lift_signatures(
        std::iter::once(ParsedModule {
            tree: &f.tree,
            src: &f.src,
            module: module_id,
        }),
        &analysis.linked.modules,
        interner,
    );
    for t in here {
        if !done.insert(t) {
            continue;
        }
        let Some(&idx) = resolved.bodies_by_fn.get(&t) else {
            continue;
        };
        let Some(body_node) = decls.get(&t).and_then(ck_syntax::FnDecl::body) else {
            continue;
        };
        let params = signatures
            .fn_signature(t)
            .map(|s| s.params.clone())
            .unwrap_or_default();
        let hir = lower_body(body_node, &resolved.bodies[idx], &f.src, interner);
        let body = ck_lower::lower_body(&hir, &TypeckResults::default());
        for c in crate::user_fns::user_callees(&body, &analysis.intrinsics) {
            if !done.contains(&c) {
                next.insert(c);
            }
        }
        out.push(LoweredUserFn {
            fn_id: t,
            body,
            params,
            src: &f.src,
            param_base: 0,
        });
    }
}
