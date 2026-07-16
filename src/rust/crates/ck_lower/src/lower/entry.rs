//! The pass's public entry points (`lower_body` / `_with` / `_full`) — split
//! from `lower.rs` (the walk) to keep it under the R3 per-file line-count cap.

use std::collections::HashMap;

use ck_hir::{self as hir, Symbol};
use ck_types::TypeckResults;

use crate::floor_ir::{self, BlockId, Terminator};

use super::synthetic::synthetic_base;
use super::{
    ArenaFacts, GenericStamps, ListMethods, LoopFacts, LowerError, Lowering, RaiseFacts,
    SchedulerFacts, StateFacts, SupervisorFacts, TestFacts, VariantFacts,
};

/// A fresh [`floor_ir::BodyBuilder`] carrying the checker's settled
/// scalar-leaf snapshot, so the finished `Body` hands it down to codegen
/// (`slice_primitives` Step 3).
fn settled_builder(root_span: ck_span::Span, types: &TypeckResults) -> floor_ir::BodyBuilder {
    let mut b = floor_ir::BodyBuilder::new(root_span);
    b.set_leaf_reprs(types.leaf_reprs.clone());
    b
}

/// Lower one typed HIR body into a [`floor_ir::Body`]. A per-function pass: no
/// global state, no cross-function dependency, so bodies lower in parallel.
///
/// `types` supplies the per-`ExprId` computed types the checker recorded for
/// `hir`; `src` is the body's source text (literal values fold here — LC2).
/// The [`ListMethods`] / binder-name / variant-fact inputs are empty; a body
/// that needs them uses [`lower_body_with`].
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
pub fn lower_body(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
) -> Result<floor_ir::Body, LowerError> {
    lower_body_with(
        hir,
        types,
        src,
        ListMethods::default(),
        &[],
        &VariantFacts::default(),
        (None, None),
        &GenericStamps::default(),
    )
}

/// Lower one typed HIR body with the full driver-settled inputs: the interned
/// mock-mutation method names (`methods`, E4), the per-[`LocalId`] binder
/// names (`local_names`, R2c record destructures — `ck_lower` holds no
/// interner), the variant fact table (`variant_facts`, R2d/LC5 — arm
/// tags, the per-union mixed repr rule, and the tagged-record layouts), and
/// the monomorphization stamp table (`generic_stamps`, LC6 — each generic
/// call's callee retargeted to its driver-minted specialized copy). Every
/// other behaviour matches [`lower_body`].
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
#[expect(
    clippy::too_many_arguments,
    reason = "the driver-settled inputs are each positional (methods + binder names + variant facts + the values-V4 String/EmptyString ids + generic stamps); bundling them would only hide the one-fact-per-input convention `lower_body_full` already follows"
)]
pub fn lower_body_with(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
    methods: ListMethods,
    local_names: &[Symbol],
    variant_facts: &VariantFacts,
    string_ids: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
    generic_stamps: &GenericStamps,
) -> Result<floor_ir::Body, LowerError> {
    lower_body_full(
        hir,
        types,
        src,
        methods,
        local_names,
        variant_facts,
        &crate::layout::RecordLayouts::default(),
        string_ids,
        generic_stamps,
        &RaiseFacts::default(),
        ArenaFacts::default(),
        SupervisorFacts::default(),
        TestFacts::default(),
        LoopFacts::default(),
        &StateFacts::default(),
        SchedulerFacts::default(),
    )
}

/// Lower one typed HIR body with the driver-settled inputs of
/// [`lower_body_with`] **plus** the LC10 [`RaiseFacts`] (the `Panic::raise`
/// ops, the may-raise fn set, and the per-type raise facts — `raise_lower`)
/// **plus** the FS5-Arena [`ArenaFacts`] (the alloc-retarget target —
/// `alloc_lower`) **plus** the `FS7a` [`SupervisorFacts`] (the supervisor
/// special-form targets — `supervisor_lower`) **plus** the FS-test
/// [`TestFacts`] (the test-floor special-form targets — `test_lower`) **plus**
/// the MA1.2 [`LoopFacts`] (the `while<N>` bound-exceeded target —
/// `loop_lower`; unarmed, a loop errors honestly rather than lowering an
/// unenforced bound) **plus** the `MA3c-2a` [`StateFacts`] (the actor-state
/// region + field offsets — `state_lower`; armed only on an actor `spawn` /
/// hoisted `receive` body) **plus** the `MA3c-2b` [`SchedulerFacts`] (the
/// kernel-cycle leaf + its CkLang `step` target — `scheduler_lower`; the ONE
/// sanctioned unbounded back-edge). An
/// inert (default) table keeps each slice out of the way: raise calls lower
/// as plain calls, `trap` stays unsupported, arena allocations keep the
/// `Alloc` node, and `Supervisor`/test-floor calls stay ordinary `Call`s —
/// the pre-slice honest behaviors.
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
#[expect(
    clippy::too_many_arguments,
    reason = "the LC cascade's one-fact-table-per-slice convention: each driver-settled table is positional (LC6 stamps + LC10 raise facts + FS5 arena facts + FS7a supervisor facts + FS-test facts compose)"
)]
pub fn lower_body_full(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
    methods: ListMethods,
    local_names: &[Symbol],
    variant_facts: &VariantFacts,
    record_layouts: &crate::layout::RecordLayouts,
    string_ids: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
    generic_stamps: &GenericStamps,
    raise_facts: &RaiseFacts,
    arena_facts: ArenaFacts,
    supervisor_facts: SupervisorFacts,
    test_facts: TestFacts,
    loop_facts: LoopFacts,
    state_facts: &StateFacts,
    scheduler_facts: SchedulerFacts,
) -> Result<floor_ir::Body, LowerError> {
    let root = hir.root();
    let root_span = hir.expr(root).span;
    // A body whose root is a bare (non-`Block`) expression is a mock
    // `state { }` field initializer — the one surface whose list literal stays
    // the transitional node (codegen's region init consumes it whole, LC4).
    let bare_root = (!matches!(hir.expr(root).kind, hir::ExprKind::Block { .. })).then_some(root);
    let mut cx = Lowering {
        hir,
        types,
        src,
        methods,
        local_names,
        variant_facts,
        record_layouts,
        generic_stamps,
        raise_facts,
        arena_facts,
        supervisor_facts,
        test_facts,
        loop_facts,
        state_facts,
        scheduler_facts,
        loop_factor: 1,
        builder: settled_builder(root_span, types),
        current: BlockId(0),
        next_synthetic: synthetic_base(hir, local_names),
        local_words: HashMap::new(),
        record_locals: HashMap::new(),
        bare_root,
        scopes: Vec::new(),
        checked_call_ok: None,
        body_ty: types.types.get(&root).cloned(),
    };
    cx.builder.set_string_ids(string_ids); // values V4: the two-word handle by id
    // FC-a: carry the record ABI snapshot for codegen + pre-seed record locals.
    cx.seed_records();
    // The resolver's invariant makes a fn body's root a `Block`; a mock
    // `state { }` field initializer's root is its bare value expression. Both
    // flatten to `Return`-terminated straight-line code unless a `match` (or
    // an LC10 trap merge) splits the flow.
    let tail = match &hir.expr(root).kind {
        hir::ExprKind::Block { stmts, tail } => cx.lower_scope_block(stmts, *tail, root_span)?,
        _ => Some(cx.lower_expr(root)?),
    };
    // FC-b: a mixed-union RETURN crosses BY VALUE — the tail is the union
    // value's one-word frame base, and the codegen ABI flattens the frame's
    // words at the callee (`ReturnMode::ValueWords`) / repacks them into a fresh
    // caller frame (`emit_user_call_value`), the same record word-list law. The
    // pass's old arena-copy return path is gone (FC-b).
    let end = cx.current;
    cx.builder.terminate(end, Terminator::Return(tail));
    Ok(cx.builder.finish())
}
