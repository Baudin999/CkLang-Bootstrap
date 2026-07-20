//! The **`MA3c-2a` gate's probe** — split from [`super::state`] (the layout
//! law + wrapper synthesis) to keep both under the R3 per-file line cap. See
//! [`compile_state_probe`]'s docs for the probe's five steps; the layout /
//! wrapper vocabulary it drives lives in `state.rs`.

use std::collections::HashSet;

use ck_codegen::MemTypes;
use ck_hir::{FnData, FnId, FnKind, Interner, ItemRef, LocalId, ModuleScope, Resolution};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::StateRegion;
use ck_lower::arena_cell;
use ck_lower::floor_ir::{
    Body, BodyBuilder, ConstVal, ExprKind, IndirectSig, LetBinding, ScalarBinOp, Stmt, StmtKind,
    Terminator,
};
use ck_lower::layout::ValueRepr;
use ck_resolve::{ResolvedModule, resolve_module_bodies};
use ck_span::Span;
use ck_syntax::ActorDecl;
use ck_types::Ty;

use crate::config;
use crate::user_fns::LoweredUserFn;

use super::fn_main::{body_references_fn, collect_mem_types, cross_module_callees};
use super::state::{StateLayout, read_state_layout, state_facts_for, state_init_behavior};
use super::{CompileError, Tables, user_fn_refs};

/// The `MA3c-2a` gate's compile product: the freestanding object whose entry
/// installs a REAL arena region, adopts it, runs the state-init wrapper +
/// hoisted `spawn` body, then dispatches the actor's tag-0 receive handler
/// once per message word with the region as the ABI's first word — the exit
/// code is the sum of the handlers' returned words. The layout facts ride
/// along for the gate's shape assertions.
pub struct StateProbe {
    /// The emitted freestanding object bytes (link with the crt, run in the
    /// container — the LC7 gate's chain).
    pub object: Vec<u8>,
    /// The number of state fields the validated layout carries.
    pub field_count: usize,
    /// The post-state watermark — the cursor value after spawn-side init
    /// (`16 + 8·n`), the value `MA3c-2b`'s per-dispatch reset rewinds to.
    pub watermark: u32,
}

/// Compile the app's entry actor through the REAL front-end + state +
/// hoisting path and emit the **state probe** (the `MA3c-1`
/// [`super::compile_receive_probe`] precedent, grown a real region — no
/// kernel exists to dispatch until `MA3c-2b`): the synthetic entry
///
/// 1. `region = Call(Arena::install)` — the live stdlib's acquire + header,
/// 2. stores `region` into the current-arena cell (the `adopt` shape the
///    pass emits for `Supervisor::adopt`),
/// 3. calls the state-init wrapper behavior — the reservation, the declared
///    defaults, then the hoisted user `spawn` body (spawn-side state
///    reads/writes run for REAL against the region),
/// 4. `CallIndirect`s the actor's tag-0 handler once per `words[i]` under
///    the two-word ABI `(region, word)` — the SAME region every dispatch,
///    so a handler's `with mut` store PERSISTS into the next dispatch's
///    read,
/// 5. exits with the sum of the returned words (exact-value: a stale read,
///    lost write, offset swap, or skipped default each shift the sum).
///
/// # Errors
/// [`CompileError`] for front-end/type diagnostics, a recursion-rule
/// violation, a state block outside the bootstrap frame, an actor without
/// state or without a word-returning `receive` slot, or any hoisting /
/// codegen failure.
pub fn compile_state_probe(
    app_root: &std::path::Path,
    stdlib_root: &std::path::Path,
    words: &[i64],
) -> Result<StateProbe, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = super::render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }
    if let Some(rendered) =
        super::recursion::analyze_app_recursion(app_root, stdlib_root, None)?.rendered
    {
        return Err(CompileError::FrontEnd(rendered));
    }
    let mut interner = Interner::new();
    // The state probe is a driver-internal fixture (test-only, `MA3c-1`), not a
    // user `ckc run`/`test` — so it fixes the backend level at the validated
    // default rather than plumbing a `--opt` flag it has no CLI to receive.
    let analysis =
        super::analyze_closure(&loaded, &mut interner, ck_codegen::BackendOpt::default());
    let tables = super::typecheck::typecheck_app_closure(
        &loaded,
        app_root,
        None,
        &analysis.linked,
        &analysis.effects,
        super::typecheck::Surface::Run,
        &mut interner,
    )?;
    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(actor) = super::first_actor_decl(&f.tree) else {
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
        let resolved = resolve_module_bodies(
            &f.tree,
            &f.src,
            scope,
            &analysis.linked.modules,
            &analysis.effects,
            &mut interner,
        );
        return emit_state_probe(
            (f, scope, &resolved, actor),
            (&loaded, &analysis, &tables, app_root),
            words,
            &mut interner,
        );
    }
    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to probe",
        app_root.display()
    )))
}

/// The probe's emit half: validate the layout, hoist the receive handlers
/// and the user `spawn` body, synthesize the wrapper behavior + the probe
/// entry, lower the cross-module floor units (`Arena::install`, and
/// `Arena::alloc` iff anything allocates), and emit the freestanding object.
fn emit_state_probe(
    module: (&LoadedFile, &ModuleScope, &ResolvedModule, ActorDecl<'_>),
    project: (
        &LoadedProject,
        &super::ClosureAnalysis,
        &Tables,
        &std::path::Path,
    ),
    words: &[i64],
    interner: &mut Interner,
) -> Result<StateProbe, CompileError> {
    let (f, scope, resolved, actor) = module;
    let (loaded, analysis, tables, app_root) = project;
    let arena = super::arena::arena_wiring(analysis, interner).ok_or_else(|| {
        CompileError::FrontEnd("ckc: the state probe needs the live stdlib's Arena.ck".into())
    })?;
    let seam = super::supervisor::seam_facts(analysis, Some(arena), interner);
    let layout = read_state_layout(actor, &f.src, scope, interner)?;
    if layout.is_empty() {
        return Err(CompileError::NoMain(
            "ckc: the state probe needs an actor with a `state` block".into(),
        ));
    }
    let cx = super::receive::HoistCx {
        tables,
        seam,
        may_raise: &analysis.may_raise,
    };
    let hoisted =
        super::receive::hoist_receive_handlers((f, scope, resolved), actor, &cx, interner)?;
    let handler = probe_handler(&hoisted)?;

    // The hoisted user spawn body (armed cell facts — the run path's shape).
    let spawn_node = actor.spawn_slots().next().and_then(|s| s.body());
    let span = spawn_node.map_or(f.tree.span, |n| n.span);
    let mut hoisted_fns = hoisted.handlers;
    let spawn_id = probe_spawn_user_fn(
        (f, scope, resolved, actor),
        (&layout, spawn_node, span),
        &cx,
        &mut hoisted_fns,
        interner,
    )?;
    // Same-module callees of the handlers + spawn body, then the fns
    // themselves — one flat set (the receive probe's composition).
    let mut user_fns = super::receive::probe_user_fns(
        (f, scope, resolved),
        hoisted_fns,
        (analysis, tables),
        seam,
        interner,
    )?;
    // The wrapper behavior — reserve, defaults, call the spawn body.
    let behavior_id = push_behavior_fn(&mut user_fns, &layout, spawn_id, (span, &f.src), interner);
    // The synthetic entry carries the `Region` return type + record-ABI snapshot
    // (see `region_repr`), so codegen repacks the two-word install return.
    let entry = state_probe_entry(
        (arena.install, behavior_id, handler),
        region_repr(tables, arena.install, interner),
        words,
        f.tree.span,
    );
    emit_state_probe_object(
        (f, scope),
        (&entry, &user_fns),
        (loaded, analysis, tables, app_root),
        (seam, arena),
        (layout.fields.len(), layout.watermark()),
        interner,
    )
}

/// Build the driver-synthesized wrapper behavior (reserve, defaults, call the
/// hoisted spawn body) and push it as an emitted user fn, returning its
/// [`FnId`]. Split from [`emit_state_probe`] under the R4 function-LoC cap.
fn push_behavior_fn<'src>(
    user_fns: &mut Vec<LoweredUserFn<'src>>,
    layout: &StateLayout,
    spawn_id: Option<FnId>,
    at: (Span, &'src str),
    interner: &mut Interner,
) -> FnId {
    let (span, src) = at;
    let behavior = state_init_behavior(layout, spawn_id, span);
    let behavior_name = interner.intern("ck_actor_behavior");
    let behavior_id = interner.alloc_fn(FnData {
        name: behavior_name,
        span,
        kind: FnKind::Regular,
    });
    user_fns.push(LoweredUserFn {
        fn_id: behavior_id,
        body: behavior,
        params: vec![],
        ret: Ty::Unit,
        src,
        param_base: 0,
    });
    behavior_id
}

/// The `Region` return type + record-ABI snapshot the synthetic entry carries
/// so codegen's generic multi-word repack / flatten (FC-a) handles the two-word
/// `Region { offset, size }` the installs return (the alloc slice made `Region`
/// a genuine two-word record, so the synthetic body must carry the same facts a
/// lowered body carries).
fn region_repr(
    tables: &Tables,
    install: FnId,
    interner: &Interner,
) -> (Ty, ck_lower::layout::RecordLayouts) {
    let region_ty = tables
        .signatures
        .fn_signature(install)
        .map_or(Ty::Unknown, |s| s.ret.clone());
    (
        region_ty,
        super::record_abi::build_abi_layouts(interner, tables),
    )
}

/// The probe's dispatch target: the actor's tag-0 handler, which must
/// declare `-> Int` (the observation channel). Split from
/// [`emit_state_probe`] under the R4 function-LoC cap.
fn probe_handler(hoisted: &super::receive::HoistedReceives<'_>) -> Result<FnId, CompileError> {
    let Some(first) = hoisted.dispatch.entries.first() else {
        return Err(CompileError::NoMain(
            "ckc: the state probe needs a hoistable `receive<T>` slot to dispatch".into(),
        ));
    };
    if matches!(first.ret, Ty::Unit) {
        return Err(CompileError::NoMain(
            "ckc: the state probe's receive slot must declare `-> Int` (the observation channel)"
                .into(),
        ));
    }
    Ok(first.handler)
}

/// Hoist the probe actor's user `spawn` body as the ordinary emitted user fn
/// `ck_spawn_body` (pushed onto `hoisted_fns` — the receive-handler channel),
/// returning its minted [`FnId`]; `None` for an absent/empty spawn (the
/// wrapper then runs init only). Split from [`emit_state_probe`] under the
/// R4 function-LoC cap.
fn probe_spawn_user_fn<'src>(
    module: (
        &'src LoadedFile,
        &ModuleScope,
        &ResolvedModule,
        ActorDecl<'_>,
    ),
    state: (&StateLayout, Option<&ck_syntax::SyntaxNode>, Span),
    cx: &super::receive::HoistCx<'_>,
    hoisted_fns: &mut Vec<LoweredUserFn<'src>>,
    interner: &mut Interner,
) -> Result<Option<FnId>, CompileError> {
    let (f, scope, resolved, actor) = module;
    let (layout, spawn_node, span) = state;
    let Some(node) = spawn_node else {
        return Ok(None);
    };
    let seeds = ck_types::actor_state_seeds(actor, &f.src, scope, interner);
    let floor = probe_spawn_floor((f, scope, resolved, node), (layout, &seeds), cx, interner)?;
    if floor.is_empty() {
        return Ok(None);
    }
    let name = interner.intern("ck_spawn_body");
    let fn_id = interner.alloc_fn(FnData {
        name,
        span,
        kind: FnKind::Regular,
    });
    hoisted_fns.push(LoweredUserFn {
        fn_id,
        body: floor,
        params: vec![],
        ret: Ty::Unit,
        src: &f.src,
        param_base: 0,
    });
    Ok(Some(fn_id))
}

/// The probe's codegen tail: effect dispatch, same-module mem types, the
/// cross-module floor units (`Arena::install` + transitive; `Arena::alloc`
/// iff referenced — their mem types merge in), then the freestanding object.
/// Split from [`emit_state_probe`] under the R4 function-LoC cap.
fn emit_state_probe_object(
    module: (&LoadedFile, &ModuleScope),
    lowered: (&Body, &[LoweredUserFn<'_>]),
    project: (
        &LoadedProject,
        &super::ClosureAnalysis,
        &Tables,
        &std::path::Path,
    ),
    wiring: (super::SeamFacts, super::arena::ArenaWiring),
    shape: (usize, u32),
    interner: &mut Interner,
) -> Result<StateProbe, CompileError> {
    let (f, scope) = module;
    let (entry, user_fns) = lowered;
    let (loaded, analysis, tables, app_root) = project;
    let (seam, arena) = wiring;
    let (field_count, watermark) = shape;
    let env_config = config::load_env_config(app_root, config::DEFAULT_ENV);
    let label = f.path.display().to_string();
    let dispatch_ops = super::resolve_dispatch(
        entry,
        user_fns,
        &analysis.providers,
        &env_config,
        interner,
        &label,
        &f.src,
        analysis.asserts,
    )?;
    let mut mem_types = MemTypes::new();
    let mem_bodies: Vec<(Option<FnId>, &Body)> = std::iter::once((None, entry))
        .chain(user_fns.iter().map(|u| (Some(u.fn_id), &u.body)))
        .collect();
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        &mem_bodies,
        interner,
        (&tables.field_types, &f.path),
        &mut mem_types,
    )?;
    // A fresh LC6 registry: the state-probe path threads no entry-minted stamps,
    // so cross-module generics stay out of its frame (unchanged).
    let mut mono = super::mono::MonoTable::new();
    let floor_fns = super::cross_module::lower_cross_module_fns(
        probe_floor_targets(entry, user_fns, analysis, arena),
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mem_types,
        &mut mono,
    )?;
    let mut all_fns = user_fn_refs(user_fns);
    all_fns.extend(user_fn_refs(&floor_fns));
    let variants = super::build_variant_tags(interner);
    let object = ck_codegen::emit_fn_main_object_freestanding(
        entry,
        &f.src,
        &analysis.intrinsics,
        &dispatch_ops,
        &all_fns,
        analysis.asserts,
        &variants,
        &mem_types,
        &analysis.reshape,
        true,
        None,
        analysis.opt,
    )
    .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))?;
    Ok(StateProbe {
        object,
        field_count,
        watermark,
    })
}

/// The probe's cross-module floor targets: `Arena::install` always (the
/// entry's real acquire), the entry/user-fn set's cross-module direct
/// callees, and `Arena::alloc` iff anything allocates — the
/// [`super::supervisor`] `floor_targets` shape. Split from
/// [`emit_state_probe_object`] under the R4 function-LoC cap.
fn probe_floor_targets(
    entry: &Body,
    user_fns: &[LoweredUserFn<'_>],
    analysis: &super::ClosureAnalysis,
    arena: super::arena::ArenaWiring,
) -> HashSet<FnId> {
    let mut targets: HashSet<FnId> = std::iter::once(arena.install).collect();
    targets.extend(cross_module_callees(
        entry,
        user_fns,
        &[],
        (&analysis.intrinsics, Some(arena)),
    ));
    if std::iter::once(entry)
        .chain(user_fns.iter().map(|u| &u.body))
        .any(|b| body_references_fn(b, arena.alloc))
    {
        targets.insert(arena.alloc);
    }
    targets
}

/// Lower the actor's `spawn` body for the probe — the run path's exact
/// composition (seeded slot types, armed cell state facts, per-module raise
/// facts, per-body variant facts) over the probe's [`super::receive::HoistCx`]
/// inputs.
fn probe_spawn_floor(
    module: (
        &LoadedFile,
        &ModuleScope,
        &ResolvedModule,
        &ck_syntax::SyntaxNode,
    ),
    state: (&StateLayout, &[(Span, Ty)]),
    cx: &super::receive::HoistCx<'_>,
    interner: &mut Interner,
) -> Result<Body, CompileError> {
    let (f, scope, resolved, body_node) = module;
    let (layout, seeds) = state;
    let resolved_body = resolved
        .slot_bodies
        .get(&body_node.span)
        .ok_or_else(|| CompileError::Codegen("ckc: actor `spawn` has no resolved body".into()))?;
    let hir = ck_resolve::lower_body(body_node, resolved_body, &f.src, interner);
    let types = super::typecheck::slot_body_types(
        &hir,
        body_node,
        resolved_body,
        seeds,
        cx.tables,
        &f.src,
        scope,
        interner,
    );
    let state_facts = state_facts_for(layout, resolved_body, StateRegion::Cell);
    let raise_facts =
        super::raise::build_raise_facts(interner, &cx.tables.field_types, resolved, cx.may_raise);
    let variant_facts = super::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        &hir,
        interner,
        &cx.tables.payload_types,
    );
    let record_layouts = super::record_abi::build_abi_layouts(interner, cx.tables);
    // Operators B2 / debt #35: arm the resolved-method table so an
    // operator (now a `MethodCall`) / trait call in this body rewrites to
    // its `(ImplId, method) → FnId` `Call`, as the main path does.
    let method_impls =
        crate::compile::mono::method_impls_for_body(&hir, &types, interner, cx.tables);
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
        cx.seam.arena,
        cx.seam.supervisor,
        cx.seam.test,
        cx.seam.loops,
        &state_facts,
        cx.seam.scheduler,
    )
    .map_err(|e| super::lowering_failed(&e))
}

/// The synthetic probe entry (see [`compile_state_probe`]'s five steps):
/// install → adopt → behavior → one `CallIndirect` per message word over
/// the SAME region → return the sum. Every node carries a real source span
/// (the projection invariant).
fn state_probe_entry(
    fns: (FnId, FnId, FnId),
    region_repr: (Ty, ck_lower::layout::RecordLayouts),
    words: &[i64],
    span: Span,
) -> Body {
    let (install, behavior, handler) = fns;
    let (region_ty, record_layouts) = region_repr;
    let mut b = BodyBuilder::new(span);
    // The record-ABI snapshot the synthesized body is lowered under (FC-a) —
    // the same table a lowered body carries, so codegen resolves `Region`'s
    // two-word crossing shape by `TypeId`.
    b.set_record_layouts(record_layouts);
    let entry = b.entry();
    // region = Arena::install() — the real acquire; recording its two-word
    // `Region { offset, size }` return type lets the caller repack it into a
    // frame (its base is the local's one bound word).
    let callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(install))), span);
    let call = b.alloc(
        ExprKind::Call {
            callee,
            args: vec![],
        },
        span,
    );
    b.record_type(call, region_ty.clone());
    let region = LocalId(0);
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Let {
                binding: LetBinding::Simple(Some(region)),
                value: call,
            },
            span,
        },
    );
    // Adopt: store the whole two-word `Region` into the 16-byte cell (word 0
    // offset, word 1 size — the `Supervisor::adopt` shape `Arena::alloc` reads
    // back): typing the value `Region` routes it through codegen's generic
    // record-flatten store, never a lone frame pointer.
    let slot = b.cell_base(arena_cell::SYMBOL, arena_cell::SIZE, span);
    let region_ref = b.alloc(ExprKind::Ref(Resolution::Local(region)), span);
    b.record_type(region_ref, region_ty);
    let adopt = b.alloc(
        ExprKind::Store {
            addr: slot,
            offset: 0,
            value: region_ref,
        },
        span,
    );
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Expr(adopt),
            span,
        },
    );
    // The wrapper behavior: reservation → defaults → the user spawn body.
    let bcallee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(behavior))), span);
    let bcall = b.alloc(
        ExprKind::Call {
            callee: bcallee,
            args: vec![],
        },
        span,
    );
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Expr(bcall),
            span,
        },
    );
    let sum = push_probe_dispatches(&mut b, (entry, region, handler), words, span);
    b.terminate(entry, Terminator::Return(sum));
    b.finish()
}

/// Push one `CallIndirect` per message word — the SAME region word every
/// time (persistence is the point: a fresh region per dispatch would reset
/// the state) — binding each returned word, and fold the bound words into
/// the exit sum. Split from [`state_probe_entry`] under the R4 fn-LoC cap.
fn push_probe_dispatches(
    b: &mut BodyBuilder,
    at: (ck_lower::floor_ir::BlockId, LocalId, FnId),
    words: &[i64],
    span: Span,
) -> Option<ck_lower::floor_ir::ExprId> {
    let (entry, region, handler) = at;
    let mut bound: Vec<LocalId> = Vec::new();
    for (i, &word) in words.iter().enumerate() {
        let fn_ptr = b.alloc(ExprKind::FuncAddr { func: handler }, span);
        // The handler's two-word ABI takes the region as ONE word — its base,
        // i.e. `Region.offset` (the state fields sit at base + offset). Project
        // word 0 out of the repacked two-word region frame (the ordinary
        // record-projection `Load`), never pass the frame pointer.
        let region_base = b.alloc(ExprKind::Ref(Resolution::Local(region)), span);
        let r = b.alloc(
            ExprKind::Load {
                addr: region_base,
                offset: 0,
                repr: ValueRepr::Int,
            },
            span,
        );
        let msg = b.alloc(ExprKind::Const(ConstVal::int_word(word)), span);
        let call = b.alloc(
            ExprKind::CallIndirect {
                fn_ptr,
                sig: IndirectSig {
                    params: vec![ValueRepr::Int, ValueRepr::Int],
                    ret: Some(ValueRepr::Int),
                },
                args: vec![r, msg],
            },
            span,
        );
        let local = LocalId(1 + u32::try_from(i).unwrap_or(0));
        b.push_stmt(
            entry,
            Stmt {
                kind: StmtKind::Let {
                    binding: LetBinding::Simple(Some(local)),
                    value: call,
                },
                span,
            },
        );
        bound.push(local);
    }
    let mut sum: Option<ck_lower::floor_ir::ExprId> = None;
    for local in bound {
        let read = b.alloc(ExprKind::Ref(Resolution::Local(local)), span);
        sum = Some(match sum {
            None => read,
            Some(acc) => b.alloc(
                ExprKind::ScalarOp {
                    op: ScalarBinOp::Add,
                    ty: ck_hir::LeafRepr::word_int(),
                    a: acc,
                    b: read,
                },
                span,
            ),
        });
    }
    sum
}
