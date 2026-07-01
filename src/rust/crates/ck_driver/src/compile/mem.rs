//! FS5.1 — the **per-actor arena-size driver query**.
//!
//! `docs/impl/memory-model/arenas.md` locks the per-actor model
//! `per_actor = state region + (concurrent_entries × call stack) + mailbox`.
//! FS5.0 landed the composition core (`ck_types::arena_size`) and FS5.1 the
//! body-allocation analysis (`ck_lower::arena`) + the pure deepest-chain math
//! (`ck_types::deepest_chain`). This module is the **integration point** that
//! wires them to a real corpus actor: given an app closure, it discovers the
//! entry actor, walks its transitive user-fn call graph, sizes each frame, and
//! assembles the actor's [`ArenaSize`]. FS5's `--mem` flag will *call* this; this
//! slice only builds the query (no flag, no binary run — pure static analysis).
//!
//! # What is wired vs. not (honest gaps)
//!
//! - **State region** — the actor's persistent (`with`-state) field types. No
//!   corpus actor declares state today, so this reads as **0 bytes**; the
//!   plumbing sums `type_size` over the fields when they exist.
//! - **Call stack** — the deepest reachable call chain's summed frame footprint
//!   (`recursion_depth = 1`; FS5.2 owns `fn rec<N>`). This is fully wired: the
//!   spawn body + its transitive user-fn callees, each frame sized by
//!   `ck_lower::arena::frame_alloc_footprint`.
//! - **Mailbox** — `0` (the front-end has no `send`/`Mailbox<Msg, N>`).
//! - **Types on the run path** — bodies are lowered with an **empty**
//!   `TypeckResults` (mirroring the actor-emit path), so an allocation's value
//!   type is absent and it is reported **unbounded**
//!   ([`ck_types::UnboundedReason::UntypedAllocation`]) — honest, never a
//!   fabricated number. A future typed run path yields exact bytes with no change
//!   here.

use std::path::Path;

use ck_hir::{Interner, ItemRef};
use ck_resolve::{lower_body, resolve_module_bodies};
use ck_types::{
    ArenaSize, CallGraph, InternerLayout, Mailbox, ParsedModule, TypeSize, TypeckResults,
    assemble_arena, build_field_types, build_payload_types, deepest_chain, lift_signatures,
};

use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns, user_callees};

use super::{CompileError, analyze_closure, first_actor_decl, render_closure_diagnostics};

/// Compute the per-actor [`ArenaSize`] of the app's entry `actor` — the FS5.1
/// query FS's `--mem` will surface. Loads the closure (app + injected stdlib),
/// finds the entry actor, and assembles `state + call stack + mailbox` per the
/// locked model. A fully-bounded actor reports exact bytes; an actor that
/// allocates through a bare `String` (the corpus greeter) reports its bounded
/// part **plus** the unbounded component, path-tagged by region.
///
/// # Errors
/// [`CompileError::FrontEnd`] if the closure raises a front-end diagnostic;
/// [`CompileError::NoMain`] if the app declares no `actor`;
/// [`CompileError::Codegen`] propagated from user-fn discovery (a callee outside
/// this slice's return-shape frame).
pub fn actor_arena_size(app_root: &Path, stdlib_root: &Path) -> Result<ArenaSize, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }

    let mut interner = Interner::new();
    let analysis = analyze_closure(&loaded, &mut interner);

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
        return size_actor_in_file(actor, f, module_id, scope, &analysis, &mut interner);
    }

    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to size",
        app_root.display()
    )))
}

/// Size the entry `actor` declared in `f`: resolve + lift its module, lower its
/// spawn body (empty `TypeckResults`, the run-path shape), discover its
/// transitive user-fn callees, and assemble the arena from the call graph. An
/// empty / absent `spawn` allocates nothing → a fully-bounded zero arena.
fn size_actor_in_file(
    actor: ck_syntax::ActorDecl<'_>,
    f: &ck_load::LoadedFile,
    module_id: ck_hir::ModuleId,
    scope: &ck_hir::ModuleScope,
    analysis: &super::ClosureAnalysis,
    interner: &mut Interner,
) -> Result<ArenaSize, CompileError> {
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
    let Some(entry_floor) = lower_spawn_entry(actor, &resolved, &f.src, interner) else {
        return Ok(assemble_arena(
            &TypeSize::default(),
            &TypeSize::default(),
            empty_mailbox(),
        ));
    };
    let cx = DiscoveryCx {
        tree: &f.tree,
        src: &f.src,
        scope,
        resolved: &resolved,
        intrinsics: &analysis.intrinsics,
        signatures: &signatures,
    };
    let user_fns = collect_user_fns(&entry_floor, &cx, interner)?;
    Ok(size_from_entry(
        &entry_floor,
        &user_fns,
        f,
        module_id,
        scope,
        analysis,
        interner,
    ))
}

/// Lower the actor's `spawn` body to Floor IR with an **empty** `TypeckResults`
/// — the same shape the actor-emit path uses, so an allocation with no computed
/// type is honestly reported unbounded rather than guessed. `None` when the actor
/// has no `spawn` body (nothing to size).
fn lower_spawn_entry(
    actor: ck_syntax::ActorDecl<'_>,
    resolved: &ck_resolve::ResolvedModule,
    src: &str,
    interner: &mut Interner,
) -> Option<ck_lower::floor_ir::Body> {
    let node = actor.spawn_slots().next().and_then(|s| s.body())?;
    let rb = resolved.slot_bodies.get(&node.span)?;
    let hir = lower_body(node, rb, src, interner);
    Some(ck_lower::lower_body(&hir, &TypeckResults::default()))
}

/// Assemble the [`ArenaSize`] from a lowered entry + its discovered callees: build
/// the type-layout tables (each needs `&mut interner`) BEFORE the immutable
/// borrow the layout takes, build the reachable call graph, take its deepest
/// chain as the call-stack region, and compose `state + stack + mailbox`. Corpus
/// actors declare no `with`-state, so the state region is empty today.
fn size_from_entry(
    entry: &ck_lower::floor_ir::Body,
    user_fns: &[LoweredUserFn<'_>],
    f: &ck_load::LoadedFile,
    module_id: ck_hir::ModuleId,
    scope: &ck_hir::ModuleScope,
    analysis: &super::ClosureAnalysis,
    interner: &mut Interner,
) -> ArenaSize {
    let page = || ParsedModule {
        tree: &f.tree,
        src: &f.src,
        module: module_id,
    };
    let field_types =
        build_field_types(std::iter::once(page()), &analysis.linked.modules, interner);
    let payload_types =
        build_payload_types(std::iter::once(page()), &analysis.linked.modules, interner);
    let list_id = scope
        .lookup(interner.intern("List"))
        .and_then(|e| match e.item {
            ItemRef::Type(id) => Some(id),
            _ => None,
        });
    let layout = InternerLayout::new(interner, &field_types, &payload_types, list_id);

    let graph = build_call_graph(entry, user_fns, &analysis.intrinsics, &layout);
    let stack = deepest_chain(&graph, 0);
    let state = TypeSize::default();
    assemble_arena(&state, &stack, empty_mailbox())
}

/// The mailbox factor for a real actor today: `0` (no `send` in the front-end).
const fn empty_mailbox() -> Mailbox {
    Mailbox {
        max_messages: 0,
        message_size: 0,
    }
}

/// Build the reachable [`CallGraph`]: node `0` is the entry (spawn) body, nodes
/// `1..` are the discovered transitive user-fn callees. Each node's frame is its
/// body's [`ck_lower::arena::frame_alloc_footprint`]; each node's edges are its
/// direct non-intrinsic `fn` callees mapped to their node indices (a cross-module
/// callee not in the discovered set is skipped — it is not on this graph).
fn build_call_graph(
    entry: &ck_lower::floor_ir::Body,
    user_fns: &[LoweredUserFn<'_>],
    intrinsics: &ck_lower::codegen::IntrinsicTargets,
    layout: &InternerLayout<'_>,
) -> CallGraph {
    let mut index_of = std::collections::HashMap::new();
    for (i, u) in user_fns.iter().enumerate() {
        index_of.insert(u.fn_id, i + 1);
    }
    let edges = |body: &ck_lower::floor_ir::Body| -> Vec<usize> {
        user_callees(body, intrinsics)
            .into_iter()
            .filter_map(|id| index_of.get(&id).copied())
            .collect()
    };

    let mut graph = CallGraph::new();
    graph.add_node(
        ck_lower::arena::frame_alloc_footprint(entry, layout),
        edges(entry),
    );
    for u in user_fns {
        graph.add_node(
            ck_lower::arena::frame_alloc_footprint(&u.body, layout),
            edges(&u.body),
        );
    }
    graph
}
