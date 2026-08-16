//! The pass's public entry points (`lower_body` / `_with` / `_full`) — split
//! from `lower.rs` (the walk) to keep it under the R3 per-file line-count cap.

use std::collections::HashMap;

use ck_hir::{self as hir, Symbol};
use ck_types::TypeckResults;

use crate::floor_ir::{self, BlockId, Terminator};

use super::synthetic::synthetic_base;
use super::{
    ArenaFacts, ConstFacts, GenericStamps, ListMethods, LoopFacts, LowerError, Lowering,
    MethodImpls, RaiseFacts, SeatFacts, TrailFacts, VariantFacts,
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
    reason = "the driver-settled inputs are each positional (methods + binder names + variant facts + the well-known `List` id + generic stamps); bundling them would only hide the one-fact-per-input convention `lower_body_full` already follows"
)]
pub fn lower_body_with(
    hir: &hir::Body,
    types: &TypeckResults,
    src: &str,
    methods: ListMethods,
    local_names: &[Symbol],
    variant_facts: &VariantFacts,
    well_known: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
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
        well_known,
        generic_stamps,
        &MethodImpls::default(),
        &ConstFacts::default(),
        &RaiseFacts::default(),
        ArenaFacts::default(),
        LoopFacts::default(),
        &super::seats::SeatFacts::default(),
        TrailFacts::default(),
    )
}

/// Lower one typed HIR body with the driver-settled inputs of
/// [`lower_body_with`] **plus** the LC10 [`RaiseFacts`] (the `Panic::raise`
/// ops, the may-raise fn set, and the per-type raise facts — `raise_lower`)
/// **plus** the FS5-Arena [`ArenaFacts`] (the alloc-retarget target —
/// `alloc_lower`) **plus** the MA1.2 [`LoopFacts`] (the `while<N>`
/// bound-exceeded target — `loop_lower`; unarmed, a loop errors honestly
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
    methods: ListMethods,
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
    loop_facts: LoopFacts,
    seats: &SeatFacts,
    trail: TrailFacts,
) -> Result<floor_ir::Body, LowerError> {
    let root = hir.root();
    let root_span = hir.expr(root).span;
    // A bare (non-`Block`) root is a mock `state { }` field initializer — the
    // one surface whose list literal stays transitional (LC4, consumed whole).
    let bare_root = (!matches!(hir.expr(root).kind, hir::ExprKind::Block { .. })).then_some(root);
    let cx = Lowering {
        hir,
        types,
        src,
        methods,
        local_names,
        variant_facts,
        record_layouts,
        generic_stamps,
        method_impls,
        const_facts,
        raise_facts,
        arena_facts,
        loop_facts,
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
        mut_records: std::collections::HashSet::new(),
        mut_locals: super::mut_lower::MutLocals::default(),
        list_locals: HashMap::new(),
        mut_lists: std::collections::HashSet::new(),
        bare_root,
        scopes: Vec::new(),
        checked_call_ok: None,
        body_ty: types.types.get(&root).cloned(),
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
    cx.builder.set_list_id(well_known.1); // so a list-typed PARAMETER can be seeded
    // FC-a: carry the record ABI snapshot for codegen + pre-seed record locals.
    cx.seed_records();
    // The list twin, same gap one law over: a list PARAMETER carries no
    // literal to read its element shape off, so it comes from the type.
    cx.seed_lists();
    // The resolver's invariant makes a fn body's root a `Block`; a mock
    // `state { }` field initializer's root is its bare value expression. Both
    // flatten to `Return`-terminated straight-line code unless a `match` (or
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
