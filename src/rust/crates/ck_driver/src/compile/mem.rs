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
//! - **Types on the run path** — bodies are lowered with their **real**
//!   `TypeckResults` (LC1 — the spawn slot through
//!   [`ck_types::check_slot_body`], each user fn through `check_fn_body`,
//!   both against the project-global tables), so an allocation's value type is
//!   present and sized exactly: a `String` concat reports its bounded 16-byte
//!   handle **plus** an honest unbounded
//!   [`ck_types::UnboundedReason::StringContent`] component.
//!   [`ck_types::UnboundedReason::UntypedAllocation`] remains only for a body
//!   whose types genuinely cannot be computed (e.g. a fn with no lifted
//!   signature) — reported, never guessed.

use std::path::Path;

use ck_hir::{Interner, ItemRef};
use ck_resolve::{lower_body, resolve_module_bodies};
use ck_types::{
    ArenaSize, CallGraph, InternerLayout, Mailbox, TypeSize, assemble_arena, deepest_chain,
};

use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns, user_callees};

use super::{
    CompileError, Tables, analyze_closure, first_actor_decl, render_closure_diagnostics, typecheck,
};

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
    // Arena sizing is a static query that emits no object, so the backend level
    // is inert here — the validated default keeps it out of the signature.
    let analysis = analyze_closure(&loaded, &mut interner, ck_codegen::BackendOpt::default());
    // LC1: the project-global type tables the sizing pass checks each body
    // against (built un-gated — `ckc run`'s own typecheck gate already ran).
    let tables = typecheck::closure_tables(&loaded, &analysis.linked, &mut interner);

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
        return size_actor_in_file(actor, f, scope, &analysis, &tables, &mut interner);
    }

    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to size",
        app_root.display()
    )))
}

/// Size the entry `actor` declared in `f`: resolve its module, lower its spawn
/// body **typed** (LC1 — its `TypeckResults` re-checked against the
/// project-global `tables`, the same shape the actor-emit path lowers with),
/// discover its transitive user-fn callees, and assemble the arena from the call
/// graph. An empty / absent `spawn` allocates nothing → a fully-bounded zero
/// arena.
fn size_actor_in_file(
    actor: ck_syntax::ActorDecl<'_>,
    f: &ck_load::LoadedFile,
    scope: &ck_hir::ModuleScope,
    analysis: &super::ClosureAnalysis,
    tables: &Tables,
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
    // FS8: sizing mirrors the REAL (armed) entry path — the pass desugars an
    // allocation to `Call(Arena::alloc)`, and the footprint walk counts that
    // armed shape by its stamped type (`frame_alloc_footprint_with`). A
    // closure without the floor units sizes with inert facts: the `Alloc`
    // vocabulary is still counted, and the run itself will error honestly.
    let arena = super::arena::arena_wiring(analysis, interner);
    let seam = super::supervisor::seam_facts(analysis, arena, interner);
    let Some(entry_floor) =
        lower_spawn_entry(actor, &resolved, tables, scope, &f.src, interner, seam)?
    else {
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
        tables,
        seam,
        may_raise: &analysis.may_raise,
    };
    // LC6: the sizing entry threads no stamps (mirroring the actor path);
    // discovered callees still stamp through a fresh registry.
    let mut mono = super::mono::MonoTable::new();
    let user_fns = collect_user_fns(&entry_floor, &cx, interner, &mut mono, Vec::new())?;
    Ok(size_from_entry(
        &entry_floor,
        &user_fns,
        scope,
        analysis,
        tables,
        interner,
        seam.arena.alloc_target(),
    ))
}

/// Lower the actor's `spawn` body to Floor IR with its **real** `TypeckResults`
/// (LC1 — through the [`ck_types::check_slot_body`] entry, against the
/// project-global tables), so an allocation's value type is present and sized
/// exactly. `Ok(None)` when the actor has no `spawn` body (nothing to size).
#[allow(clippy::too_many_arguments)] // the FS8 armed-sizing addition: the seam facts ride beside the irreducible resolution inputs.
fn lower_spawn_entry(
    actor: ck_syntax::ActorDecl<'_>,
    resolved: &ck_resolve::ResolvedModule,
    tables: &Tables,
    scope: &ck_hir::ModuleScope,
    src: &str,
    interner: &mut Interner,
    seam: super::SeamFacts,
) -> Result<Option<ck_lower::floor_ir::Body>, CompileError> {
    let Some(node) = actor.spawn_slots().next().and_then(|s| s.body()) else {
        return Ok(None);
    };
    let Some(rb) = resolved.slot_bodies.get(&node.span) else {
        return Ok(None);
    };
    let hir = lower_body(node, rb, src, interner);
    // MA3c-2a: the sizing walk lowers the spawn body exactly as the run path
    // does — state-field seeds + armed cell facts — so a stateful actor
    // sizes instead of erroring. The state block itself is a fixed
    // `16 + 8·n` cursor reservation, not an `Arena::alloc` site, so the
    // alloc-counting walk does not price it (a declared residue: the `--mem`
    // report undercounts a stateful actor by its state-block bytes until the
    // sizing walk learns the watermark).
    let layout = super::state::read_state_layout(actor, src, scope, interner)?;
    let seeds = ck_types::actor_state_seeds(actor, src, scope, interner);
    let types = typecheck::slot_body_types(&hir, node, rb, &seeds, tables, src, scope, interner);
    let state_facts = super::state::state_facts_for(&layout, rb, ck_lower::StateRegion::Cell);
    let record_layouts = super::record_abi::build_abi_layouts(interner, tables);
    // Operators B2 / debt #35: arm the resolved-method table so an
    // operator (now a `MethodCall`) / trait call in this body rewrites to
    // its `(ImplId, method) → FnId` `Call`, as the main path does.
    let method_impls = crate::compile::mono::method_impls_for_body(&hir, &types, interner, tables);
    ck_lower::lower_body_full(
        &hir,
        &types,
        src,
        ck_lower::ListMethods::default(),
        &[],
        &ck_lower::VariantFacts::default(),
        &record_layouts,
        (interner.string_id(), interner.empty_string_id()),
        &ck_lower::GenericStamps::default(),
        &method_impls,
        &ck_lower::RaiseFacts::default(),
        seam.arena,
        seam.supervisor,
        seam.test,
        seam.loops,
        &state_facts,
        seam.scheduler,
    )
    .map(Some)
    .map_err(|e| super::lowering_failed(&e))
}

/// Assemble the [`ArenaSize`] from a lowered entry + its discovered callees:
/// adapt the project-global type tables (LC1 — no per-module re-build) as the
/// type layout, build the reachable call graph, take its deepest chain as the
/// call-stack region, and compose `state + stack + mailbox`. Corpus actors
/// declare no `with`-state, so the state region is empty today.
#[allow(clippy::too_many_arguments)] // the FS8 armed-sizing addition: the arena-alloc FnId rides beside the irreducible sizing inputs.
fn size_from_entry(
    entry: &ck_lower::floor_ir::Body,
    user_fns: &[LoweredUserFn<'_>],
    scope: &ck_hir::ModuleScope,
    analysis: &super::ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    arena_alloc: Option<ck_hir::FnId>,
) -> ArenaSize {
    let list_id = scope
        .lookup(interner.intern("List"))
        .and_then(|e| match e.item {
            ItemRef::Type(id) => Some(id),
            _ => None,
        });
    let layout = InternerLayout::new(
        interner,
        &tables.field_types,
        &tables.payload_types,
        list_id,
    );

    let graph = build_call_graph(entry, user_fns, &analysis.intrinsics, &layout, arena_alloc);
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
    intrinsics: &ck_codegen::IntrinsicTargets,
    layout: &InternerLayout<'_>,
    arena_alloc: Option<ck_hir::FnId>,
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
        ck_lower::arena::frame_alloc_footprint_with(entry, layout, arena_alloc),
        edges(entry),
    );
    for u in user_fns {
        graph.add_node(
            ck_lower::arena::frame_alloc_footprint_with(&u.body, layout, arena_alloc),
            edges(&u.body),
        );
    }
    graph
}
