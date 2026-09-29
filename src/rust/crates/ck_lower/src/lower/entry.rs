//! The pass's public entry points (`lower_body` / `_with` / `_full`) — split
//! from `lower.rs` (the walk) to keep it under the R3 per-file line-count cap.

use std::collections::HashMap;

use ck_hir::{self as hir, Symbol};
use ck_types::TypeckResults;

use crate::floor_ir::{self, BlockId, Terminator};

use super::synthetic::synthetic_base;
use super::{
    ArenaFacts, BoundsFacts, ConstFacts, GenericStamps, LowerError, Lowering, MethodImpls,
    RaiseFacts, SeatFacts, TrailFacts, VariantFacts,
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
/// The binder-name / variant-fact inputs are empty; a body that needs them
/// uses [`lower_body_with`].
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
        &[],
        &VariantFacts::default(),
        (None, None),
        &GenericStamps::default(),
    )
}

/// Lower one typed HIR body with the full driver-settled inputs: the
/// per-[`LocalId`] binder names (`local_names`, R2c record destructures — `ck_lower` holds no
/// interner), the variant fact table (`variant_facts`, R2d/LC5 — arm
/// tags, the per-union mixed repr rule, and the tagged-record layouts), and
/// the monomorphization stamp table (`generic_stamps`, LC6 — each generic
/// call's callee retargeted to its driver-minted specialized copy). Every
/// other behaviour matches [`lower_body`].
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
pub fn lower_body_with(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
    local_names: &[Symbol],
    variant_facts: &VariantFacts,
    well_known: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
    generic_stamps: &GenericStamps,
) -> Result<floor_ir::Body, LowerError> {
    lower_body_full(
        hir,
        types,
        src,
        local_names,
        variant_facts,
        &crate::layout::RecordLayouts::default(),
        well_known,
        generic_stamps,
        &MethodImpls::default(),
        &ConstFacts::default(),
        &RaiseFacts::default(),
        ArenaFacts::default(),
        BoundsFacts::default(),
        &super::seats::SeatFacts::default(),
        TrailFacts::default(),
    )
}

/// Lower one typed HIR body with the driver-settled inputs of
/// [`lower_body_with`] **plus** the LC10 [`RaiseFacts`] (the `Panic::raise`
/// ops, the may-raise fn set, and the per-type raise facts — `raise_lower`)
/// **plus** the FS5-Arena [`ArenaFacts`] (the alloc-retarget target —
/// `alloc_lower`) **plus** the [`BoundsFacts`] (the `while<N>` guard's
/// bound-exceeded target, `loop_lower`, and the list index guard's two raise
/// targets, `list_len`; unarmed, a loop or a list index errors honestly
/// rather than lowering an unenforced bound). An inert (default) table keeps
/// each slice out of the way: raise calls lower as plain calls, `trap` stays
/// unsupported, arena allocations keep the `Alloc` node — the pre-slice honest
/// behaviors.
///
/// # Errors
/// A [`LowerError`] for a construct the pass cannot desugar (see the enum).
#[expect(
    clippy::too_many_arguments,
    reason = "the LC cascade's one-fact-table-per-slice convention: each driver-settled table is positional (LC6 stamps + LC10 raise facts + FS5 arena facts compose)"
)]
pub fn lower_body_full(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
    local_names: &[Symbol],
    variant_facts: &VariantFacts,
    record_layouts: &crate::layout::RecordLayouts,
    // The `(String, List)` ids the pass NAMES types with — never a repr.
    well_known: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
    generic_stamps: &GenericStamps,
    method_impls: &MethodImpls,
    const_facts: &ConstFacts,
    raise_facts: &RaiseFacts,
    arena_facts: ArenaFacts,
    bounds_facts: BoundsFacts,
    seats: &SeatFacts,
    trail: TrailFacts,
) -> Result<floor_ir::Body, LowerError> {
    let root = hir.root();
    let root_span = hir.expr(root).span;
    let cx = Lowering {
        hir,
        types,
        src,
        local_names,
        variant_facts,
        record_layouts,
        generic_stamps,
        method_impls,
        const_facts,
        raise_facts,
        arena_facts,
        bounds_facts,
        seats,
        trail_capacity: trail.capacity,
        // A body with no user declaration (an entry shell, a synthesized
        // wrapper) reports its own root — an honest span, never a zero.
        fn_site: trail.fn_site.unwrap_or(root_span),
        loop_factor: 1,
        builder: settled_builder(root_span, types),
        current: BlockId(0),
        next_synthetic: synthetic_base(hir, local_names),
        local_words: HashMap::new(),
        record_locals: HashMap::new(),
        mut_locals: super::mut_lower::MutLocals::default(),
        mut_frames: std::collections::HashSet::new(),
        scopes: Vec::new(),
        defer_exits: Vec::new(),
        self_fn: trail.fn_id,
        propagations: 0,
    };
    drive(cx, well_known, root_span)
}

/// Seed the assembled [`Lowering`] and walk the body to a finished
/// [`floor_ir::Body`] — the tail of [`lower_body_full`], split out so that
/// entry stays under the R4 function-LoC cap as fact tables accrue (its
/// parameter list is the cap's real occupant, one line per driver-settled
/// table).
fn drive(
    mut cx: Lowering<'_>,
    // The `(String, List)` ids the pass NAMES types with — never a repr.
    well_known: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
    root_span: ck_span::Span,
) -> Result<floor_ir::Body, LowerError> {
    // Re-borrow the body out of `cx` first: the walk below needs `&mut cx`, and
    // the HIR reference is `Copy` and independent of that borrow.
    let body = cx.hir;
    let root = body.root();
    cx.builder.set_string_id(well_known.0); // to NAME a synthesized constant
    cx.builder.set_list_id(well_known.1); // so a list-typed value is recognized by its id
    // FC-a: carry the record ABI snapshot for codegen + pre-seed record locals.
    cx.seed_records();
    // A block-bodied fn's root is a `Block`; an expression-bodied fn's
    // (`fn f() -> Int = 42`) is its bare value expression. Both flatten to `Return`-terminated straight-line code unless a `match` (or
    // an LC10 trap merge) splits the flow.
    let tail = match &body.expr(root).kind {
        hir::ExprKind::Block { stmts, tail } => cx.lower_scope_block(stmts, *tail, root_span)?,
        _ => Some(cx.lower_expr(root)?),
    };
    // FC-b: a mixed-union RETURN crosses BY VALUE — the tail is the union value's
    // one-word frame base; the codegen ABI flattens/repacks its words.
    cx.builder.terminate(cx.current, Terminator::Return(tail));
    Ok(cx.builder.finish())
}
