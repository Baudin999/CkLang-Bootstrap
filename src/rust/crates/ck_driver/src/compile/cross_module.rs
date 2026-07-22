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
use super::{ClosureAnalysis, CompileError, SeamFacts, Tables, lowering_failed, typecheck};

/// Lower an arbitrary cross-module target set as codegen user fns — the FS3
/// provider fixpoint, generalized so FS5-Arena's `Arena::{alloc, install}`
/// lower through the SAME machinery: locate each target `FnId`'s declaration
/// in whatever closure module holds it, resolve that module's bodies, lower
/// the body, and queue its transitive `Item(Fn)` callees (a bounded fixpoint
/// over `done`). Each module's `Memory` turbofish widths merge into
/// `mem_types` (the FS4 map is span-keyed, so per-module entries compose).
#[allow(clippy::too_many_arguments)] // the FS3 fixpoint's inputs grew the (seam facts, mem-type sink) pair + the shared LC6 mono registry; the accumulators already ride a tuple.
pub(super) fn lower_cross_module_fns<'a>(
    mut targets: std::collections::HashSet<FnId>,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    seam: SeamFacts,
    mem_types: &mut MemTypes,
    mono: &mut MonoTable,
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
                mono,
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
#[allow(clippy::too_many_arguments)] // the FS3 per-module fixpoint step grew the (seam facts, mem-type sink) pair + the shared LC6 mono registry; the accumulators already ride a tuple.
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
    mono: &mut MonoTable,
) -> Result<(), CompileError> {
    let (done, next, out) = acc;
    let Some((scope, decls, receive_decls, here)) =
        module_targets_here(f, targets, analysis, interner, mono)
    else {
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
        // The slot-fn law for `receive` (owner, 2026-07-22): a receive slot is a
        // callable fn `Actor::receive(msg)` with no `FnDecl` (its binder is a
        // `(pattern)`, its message type the `<T>` argument), so it lowers through
        // its own seeded-binder path (`lower_receive_here`); everything else is an
        // ordinary `FnDecl` provider (`lower_provider_here`). Both yield an
        // `Option<LoweredUserFn>` and share the record epilogue below.
        let ctx: LowerHere<'_, '_> = (
            f,
            &resolved,
            tables,
            scope,
            (&raise_facts, seam),
            record_layouts,
            (&mut *mono, &analysis.intrinsics),
        );
        let lowered = if receive_decls.contains_key(&t) {
            lower_receive_here(ctx, &receive_decls, t, interner)?
        } else {
            lower_provider_here(ctx, &decls, t, interner)?
        };
        let Some(lowered) = lowered else {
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
    (&'r ck_lower::RaiseFacts, SeamFacts),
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

/// Lower one `receive` slot target (`lower_module_targets`' receive arm): its
/// body is keyed by the receive `FnId` directly (a receive slot carries no
/// generics, so it is never a stamp). `Ok(None)` if no body is recorded.
fn lower_receive_here<'a>(
    ctx: LowerHere<'a, '_>,
    receive_decls: &std::collections::HashMap<
        FnId,
        (ck_syntax::ReceiveSlot<'_>, ck_syntax::ActorDecl<'_>),
    >,
    t: FnId,
    interner: &mut Interner,
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
    let (f, resolved, tables, scope, facts, record_layouts, mono) = ctx;
    let Some(&(slot, actor)) = receive_decls.get(&t) else {
        return Ok(None);
    };
    let Some(&idx) = resolved.bodies_by_fn.get(&t) else {
        return Ok(None);
    };
    lower_receive_slot(
        f,
        (slot, actor),
        t,
        &resolved.bodies[idx],
        tables,
        scope,
        interner,
        facts,
        record_layouts,
        mono,
    )
}

/// Locate the subset of `targets` declared in one closure module `f`: the
/// module's merged scope, its `FnId → FnDecl` map, and the target ids found
/// here. `None` when the file names no linked module or holds none of the
/// targets — [`lower_module_targets`]' cheap early return.
#[allow(clippy::type_complexity)] // the (scope, fn decls, receive decls, here) bundle the fixpoint step threads.
fn module_targets_here<'a, 'b>(
    f: &'a LoadedFile,
    targets: &std::collections::HashSet<FnId>,
    analysis: &'b ClosureAnalysis,
    interner: &mut Interner,
    mono: &MonoTable,
) -> Option<(
    &'b ModuleScope,
    std::collections::HashMap<FnId, ck_syntax::FnDecl<'a>>,
    std::collections::HashMap<FnId, (ck_syntax::ReceiveSlot<'a>, ck_syntax::ActorDecl<'a>)>,
    Vec<FnId>,
)> {
    let module_id = f
        .module_name()
        .and_then(|m| analysis.linked.modules.module(interner.intern(m)))?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let decls = crate::user_fns::fn_decls_by_id(&f.tree, &f.src, scope, interner);
    let receive_decls = receive_decls_by_id(&f.tree, interner);
    // LC6: a stamp target is held by the module that declares its TEMPLATE
    // (`orig`), never the minted id — resolve through `stamp_origin` before the
    // membership test so a stamped copy is routed to its template's module. A
    // `receive` slot's `FnId` is never a stamp (it carries no generics), so it
    // is matched directly against the receive-decls map.
    let here: Vec<FnId> = targets
        .iter()
        .copied()
        .filter(|t| {
            decls.contains_key(&mono.stamp_origin(*t).map_or(*t, |(o, _)| o))
                || receive_decls.contains_key(t)
        })
        .collect();
    if here.is_empty() {
        return None;
    }
    Some((scope, decls, receive_decls, here))
}

/// Map every `receive` slot in `tree` to its `(ReceiveSlot, ActorDecl)` pair,
/// keyed by the `FnId` N1 minted for the slot's `receive` keyword span
/// (`slot_fn`) — the receive analogue of [`crate::user_fns::fn_decls_by_id`].
/// The `ActorDecl` is carried so the lowering reads the actor's `state` seeds;
/// the `ReceiveSlot` carries the body, binder pattern, and `<T>` message type.
fn receive_decls_by_id<'a>(
    tree: &'a ck_syntax::SyntaxNode,
    interner: &mut Interner,
) -> std::collections::HashMap<FnId, (ck_syntax::ReceiveSlot<'a>, ck_syntax::ActorDecl<'a>)> {
    let mut map = std::collections::HashMap::new();
    for node in ck_syntax::child_nodes(tree) {
        let Some(ck_syntax::DeclHead::Actor(actor)) = ck_syntax::DeclHead::from_node(node) else {
            continue;
        };
        for slot in actor.receive_slots() {
            let Some(key) = slot.key_span() else { continue };
            if let Some(fn_id) = interner.slot_fn(key) {
                map.insert(fn_id, (slot, actor));
            }
        }
    }
    map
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
        &mut std::collections::HashSet<FnId>,
        &mut std::collections::HashSet<FnId>,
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
    facts: (&ck_lower::RaiseFacts, SeamFacts),
    record_layouts: &ck_lower::layout::RecordLayouts,
    mono: (&mut MonoTable, &IntrinsicTargets),
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
    let (raise_facts, seam) = facts;
    let (emit_id, orig) = ids;
    let (mono_table, intrinsics) = mono;
    let Some(body_node) = fn_decl.body() else {
        return Ok(None);
    };
    // LC6 cross-module: a stamp substitutes the template's `Var` params by its
    // concrete type arguments (`stamp_origin`); a plain fn substitutes nothing.
    let sig = tables.signatures.fn_signature(orig);
    let stamp_args: Option<Vec<Ty>> = mono_table.stamp_origin(emit_id).map(|(_, a)| a.to_vec());
    let (subst, params, ret) = stamp_signature(sig, stamp_args.as_deref());
    let hir = lower_body(body_node, resolved_body, &f.src, interner);
    // The actor-`state` desugar (owner, 2026-07-21): a state-carrying fn-shaped
    // slot seeds its field types for the LC1 re-check and threads the `let mut
    // state` block the lowering materializes; `None` for every ordinary fn.
    let (types, slot_state) = seeded_slot_types(
        f,
        fn_decl,
        &hir,
        resolved_body,
        orig,
        scope,
        tables,
        interner,
    );
    let state_block = slot_state.as_ref().map(|(_, block)| block);
    // A stamp lowers the template body with its type args substituted (plan.md §5).
    let types = if stamp_args.is_some() {
        types.substituted(&subst)
    } else {
        types
    };
    // B: the provider body's own variant facts, built from its HIR (`user_fns.rs`).
    let variant_facts = provider_variant_facts(f, scope, &hir, interner, &tables.payload_types);
    let stamp_cx = stamp_args.as_ref().map(|a| (orig, a.as_slice()));
    let stamps = body_generic_stamps(&hir, &types, stamp_cx, (mono_table, intrinsics), interner)?;
    // Arm the resolved-method table for THIS cross-module body (debt #35, at the
    // one site the ruled int→float law needs): a qualified trait call in a stdlib
    // impl body (the delegating `Add` impls) rewrites to its `(ImplId, method) →
    // FnId` `Call` as `main` / same-module fns do, else it lowers `Unsupported`.
    let method_impls = crate::compile::mono::method_impls_for_body(&hir, &types, interner, tables);
    let body = ck_lower::lower_body_state(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        record_layouts,
        (interner.string_id(), interner.empty_string_id()),
        &stamps,
        &method_impls,
        raise_facts,
        seam.arena,
        seam.loops,
        state_block,
    )
    .map_err(|e| lowering_failed(&e))?;
    Ok(Some(LoweredUserFn {
        fn_id: emit_id,
        body,
        params,
        ret,
        src: &f.src,
        param_base: 0,
    }))
}

/// Lower one `receive` slot body to an owned [`LoweredUserFn`] — the slot-fn
/// law's receive arm (owner, 2026-07-22). Unlike [`lower_provider_fn`] a receive
/// slot has no [`FnDecl`]: its message binder is a `(pattern)` and its message
/// type the `<T>` generic argument, so it types through
/// [`ck_types::check_receive_body`] (the same seeded-binder checker the
/// type-check gate ran) rather than the signature-driven `fn` checker. The
/// actor's `state` block materializes exactly as a `spawn` slot's does. The
/// emitted fn takes ONE parameter (the message) whose local is bound AFTER the
/// resolver's synthetic ambients (`sender`, `stop`) and the actor item scope, so
/// `param_base` is that binder's `LocalId`, not `0`.
#[allow(clippy::too_many_arguments)] // mirrors `lower_provider_fn`'s input set; the receive slot + actor replace the FnDecl.
fn lower_receive_slot<'a>(
    f: &'a LoadedFile,
    slot_actor: (ck_syntax::ReceiveSlot<'_>, ck_syntax::ActorDecl<'_>),
    receive_fn: FnId,
    resolved_body: &ck_resolve::ResolvedBody,
    tables: &Tables,
    scope: &ModuleScope,
    interner: &mut Interner,
    facts: (&ck_lower::RaiseFacts, SeamFacts),
    record_layouts: &ck_lower::layout::RecordLayouts,
    mono: (&mut MonoTable, &IntrinsicTargets),
) -> Result<Option<LoweredUserFn<'a>>, CompileError> {
    let (slot, actor) = slot_actor;
    let (raise_facts, seam) = facts;
    let (mono_table, intrinsics) = mono;
    let Some(body_node) = slot.body() else {
        return Ok(None);
    };
    let (message_ty, _) = ck_types::receive_message_ty(slot, &f.src, scope, interner);
    let state_seeds = ck_types::actor_state_seeds(actor, &f.src, scope, interner);
    let slot_state = crate::compile::slot_state::slot_state_block(
        &f.tree,
        &f.src,
        scope,
        receive_fn,
        resolved_body,
        tables,
        interner,
    );
    let state_block = slot_state.as_ref().map(|(_, block)| block);
    let hir = lower_body(body_node, resolved_body, &f.src, interner);
    let mut discarded = Vec::new();
    let types = ck_types::check_receive_body(
        &hir,
        Some(body_node),
        slot.pattern(),
        message_ty.clone(),
        resolved_body,
        &state_seeds,
        &tables.signatures,
        &tables.coherence,
        &tables.trait_methods,
        &tables.const_eval,
        &tables.field_types,
        &tables.payload_types,
        &tables.receive_sets,
        &f.src,
        scope,
        interner,
        &mut discarded,
    );
    let variant_facts = provider_variant_facts(f, scope, &hir, interner, &tables.payload_types);
    let stamps = body_generic_stamps(&hir, &types, None, (mono_table, intrinsics), interner)?;
    let method_impls = crate::compile::mono::method_impls_for_body(&hir, &types, interner, tables);
    let body = ck_lower::lower_body_state(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        record_layouts,
        (interner.string_id(), interner.empty_string_id()),
        &stamps,
        &method_impls,
        raise_facts,
        seam.arena,
        seam.loops,
        state_block,
    )
    .map_err(|e| lowering_failed(&e))?;
    // The message binder's `LocalId` is `param_base`: the resolver binds the
    // actor item scope, then the synthetic `sender` / `stop`, then the pattern
    // binder, so the one incoming arg lands past them.
    let param_base = message_binder_local(slot, resolved_body).unwrap_or(0);
    Ok(Some(LoweredUserFn {
        fn_id: receive_fn,
        body,
        params: vec![message_ty],
        ret: Ty::Unit,
        src: &f.src,
        param_base,
    }))
}

/// The `LocalId` (as a `u32`) the receive slot's message binder resolves to —
/// the pattern's bare-name token span looked up in the body's locals. A `_` or
/// destructuring binder (no single name) yields `None`; the caller then treats
/// the fn as parameterless-bound at `0` (no corpus message is destructured).
fn message_binder_local(
    slot: ck_syntax::ReceiveSlot<'_>,
    resolved_body: &ck_resolve::ResolvedBody,
) -> Option<u32> {
    let pattern = slot.pattern()?;
    let name = binder_name(pattern)?;
    resolved_body
        .locals
        .iter()
        .position(|l| l.span == name.span)
        .map(|i| u32::try_from(i).unwrap_or(0))
}

/// The bare-name token a receive binder pattern binds — a plain `(msg)`
/// ([`Pat::Ident`]) or a type-asserted `(idValue: Int)`
/// ([`Pat::TypeAssert`] over an inner `IdentPattern`), the two forms the corpus
/// receive surface uses. `None` for `_` or a destructuring pattern (no single
/// binder — no corpus message is destructured).
fn binder_name(pattern: &ck_syntax::SyntaxNode) -> Option<ck_syntax::NameToken> {
    match ck_syntax::classify_pat(pattern) {
        ck_syntax::Pat::Ident(p) => p.name(),
        ck_syntax::Pat::TypeAssert(t) => match ck_syntax::classify_pat(t.inner()?) {
            ck_syntax::Pat::Ident(p) => p.name(),
            _ => None,
        },
        _ => None,
    }
}

/// A state-carrying slot's desugar facts: its field seeds (typing the bare
/// state reads at the LC1 re-check) paired with the `let mut state` block the
/// lowering materializes (`slot_state`).
type SlotState = (Vec<(ck_span::Span, Ty)>, ck_lower::StateBlock);

/// Settle a cross-module body's LC1 `TypeckResults` **with** the actor-`state`
/// desugar (owner, 2026-07-21): if `orig` is a state-carrying fn-shaped slot,
/// resolve its `(field seeds, StateBlock)` and seed the re-check so the bare
/// state reads (`count`, `count + N`) type; the returned block threads to the
/// lowering. A non-slot / stateless body seeds nothing — byte-identical to the
/// pre-desugar path. The owned block is returned so the caller borrows it for
/// [`ck_lower::lower_body_state`] after the (stamp) substitution runs.
#[allow(clippy::too_many_arguments)] // mirrors `fn_body_types`' input set plus the slot resolution's file / scope / tables.
fn seeded_slot_types(
    f: &LoadedFile,
    fn_decl: ck_syntax::FnDecl<'_>,
    hir: &ck_hir::Body,
    resolved_body: &ck_resolve::ResolvedBody,
    orig: FnId,
    scope: &ModuleScope,
    tables: &Tables,
    interner: &mut Interner,
) -> (ck_types::TypeckResults, Option<SlotState>) {
    let slot_state = crate::compile::slot_state::slot_state_block(
        &f.tree,
        &f.src,
        scope,
        orig,
        resolved_body,
        tables,
        interner,
    );
    let state_seeds = slot_state
        .as_ref()
        .map_or(&[][..], |(seeds, _)| seeds.as_slice());
    let types = typecheck::fn_body_types_seeded(
        fn_decl,
        hir,
        resolved_body,
        orig,
        tables,
        state_seeds,
        &f.src,
        scope,
        interner,
    );
    (types, slot_state)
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
) -> ck_lower::VariantFacts {
    crate::compile::maps::build_variant_facts(&f.tree, &f.src, scope, hir, interner, payload_types)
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
