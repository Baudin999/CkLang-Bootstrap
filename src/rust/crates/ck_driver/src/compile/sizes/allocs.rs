//! The **body-allocation** term of a frame: what one activation of a `fn` puts
//! in the arena.
//!
//! This module defines no analysis. `ck_lower::arena::frame_alloc_footprint_with`
//! is the FS5.1 body-allocation law — it walks the Floor IR, prices every record
//! construction / list buffer / `String` concat by the same `type_size` used
//! everywhere else, and scales each site by `Body::alloc_factor`, the MA1.2 loop
//! bound (nested loops multiply). All this module does is **hand it a body**.
//!
//! Getting one means lowering, and lowering is a per-module fact set, so the
//! work splits across the query's two phases exactly as everything else does:
//!
//! - **phase A** (`&mut Interner`) builds the per-file lowering facts and lowers
//!   each fn's checked HIR to Floor IR, keeping the owned [`floor_ir::Body`];
//! - **phase B** (`&Interner`, one layout) prices it.
//!
//! # Coverage, measured
//!
//! Swept over `tests/corpus`: of the 115 project directories, 106 satisfy the
//! query's precondition, and across those the pass is handed **834** app-owned
//! bodies (694 `fn` + 140 `test fn`; every one of them has a body — no corpus
//! app declares a bodiless signature). **832 lower here; 2 fail**, both
//! `LowerError::Destructure`, both in `let_destructure` / `let_destructure_wide`.
//!
//! A body that does not lower is **not** counted as zero: its allocation term is
//! reported unbounded and the fn carries a note naming the error, because "we
//! could not measure this" and "this allocates nothing" are different claims and
//! only one of them is true.

use ck_hir::Interner;
use ck_load::LoadedFile;
use ck_lower::floor_ir;
use ck_resolve::{ResolvedBody, ResolvedModule};
use ck_syntax::FnDecl;
use ck_types::{InternerLayout, TypeSize, TypeckResults, UnboundedReason};

use super::super::{ClosureAnalysis, SeamFacts, Tables};

/// The closure-wide lowering inputs, built once per query rather than per fn:
/// the value-type ABI rows every body projects through, the FS5-Arena /
/// MA1.2-loop seam, and the `Arena::alloc` handle the armed shape counts as an
/// allocation site.
pub(super) struct LowerInputs {
    layouts: ck_lower::layout::RecordLayouts,
    seam: SeamFacts,
    /// The T4 module-const fold, cloned off the analysis so a measured body's
    /// const references lower exactly as the emit path's do.
    consts: ck_lower::ConstFacts,
    /// The located `Arena::alloc`, so a pass-retargeted allocation is priced as
    /// the `Alloc` node it desugared from.
    pub(super) arena_alloc: Option<ck_hir::FnId>,
}

impl LowerInputs {
    /// Build the closure-wide inputs off an already-analyzed closure.
    pub(super) fn new(
        analysis: &ClosureAnalysis,
        tables: &Tables,
        interner: &mut Interner,
    ) -> Self {
        let wiring = super::super::arena::arena_wiring(analysis, interner);
        Self {
            layouts: super::super::record_abi::build_abi_layouts(interner, tables),
            // The SIZE query lowers to see what a body allocates; it emits no
            // object and reads no trail, so the capacity stays `0` — the
            // number this very pass is folding cannot also be its own input.
            seam: super::super::arena::seam_facts(analysis, wiring, interner, 0),
            consts: analysis.consts.clone(),
            arena_alloc: wiring.map(|w| w.alloc),
        }
    }
}

/// One module file's lowering facts — the LC10 raise set, derived once for the
/// file rather than once per fn.
pub(super) struct FileFacts {
    raise: ck_lower::RaiseFacts,
}

impl FileFacts {
    /// Derive one file's facts from its already-resolved bodies.
    pub(super) fn new(
        resolved: &ResolvedModule,
        analysis: &ClosureAnalysis,
        tables: &Tables,
        interner: &mut Interner,
    ) -> Self {
        Self {
            raise: super::super::raise::build_raise_facts(
                interner,
                &tables.field_types,
                resolved,
                &analysis.may_raise,
            ),
        }
    }
}

/// One fn body's Floor IR, or the reason it has none — the phase-A half.
pub(super) enum LoweredBody {
    /// The lowered body, ready to price.
    Floor(Box<floor_ir::Body>),
    /// The body did not lower; the string names the `ck_lower::LowerError`
    /// variant, so the report can say what it could not measure.
    Unlowerable(String),
}

/// Lower one fn's checked body to Floor IR, through the same
/// `ck_lower::lower_body_full` the emit path uses and with the same facts. The
/// LC6 generic stamps are deliberately empty: a stamp is a *call-site*
/// instantiation the emit path discovers by monomorphizing, and this query
/// reports the template's own frame, not one stamp's.
pub(super) fn lower(
    f: &LoadedFile,
    scope: &ck_hir::ModuleScope,
    decl: FnDecl<'_>,
    body: (&ck_hir::Body, &TypeckResults, &ResolvedBody),
    ctx: (&LowerInputs, &FileFacts, &Tables),
    interner: &mut Interner,
) -> Option<LoweredBody> {
    let (hir, types, resolved_body) = body;
    let (inputs, file, tables) = ctx;
    decl.body()?;
    let variants = super::super::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        hir,
        interner,
        &tables.payload_types,
        &tables.field_types,
    );
    let stamps = ck_lower::GenericStamps::default();
    let method_impls = super::super::mono::method_impls_for_body(hir, types, &stamps, tables);
    let seats = super::super::seat_resolve::seat_facts_for(f, resolved_body, tables);
    Some(
        match ck_lower::lower_body_full(
            hir,
            types,
            &f.src,
            ck_lower::ListMethods::default(),
            &[],
            &variants,
            &inputs.layouts,
            (interner.string_id(), interner.list_id()),
            &stamps,
            &method_impls,
            &inputs.consts,
            &file.raise,
            inputs.seam.arena,
            inputs.seam.bounds,
            &seats,
            ck_lower::TrailFacts::for_body(inputs.seam.trail_capacity, decl.name().map(|n| n.span)),
        ) {
            Ok(floor) => LoweredBody::Floor(Box::new(floor)),
            Err(e) => LoweredBody::Unlowerable(lower_error_label(&e)),
        },
    )
}

/// The `LowerError` variant's name — the *variant*, never its rendered prose, so
/// rewording a message cannot change what the report says.
fn lower_error_label(e: &ck_lower::LowerError) -> String {
    let rendered = format!("{e:?}");
    rendered
        .split(['(', ' '])
        .next()
        .unwrap_or("LowerError")
        .to_owned()
}

/// The arena bytes one activation of this body allocates — the phase-B half.
///
/// A body that did not lower yields an **unbounded** term, not a zero: the query
/// reports what it could not measure rather than implying the body allocates
/// nothing.
pub(super) fn footprint(
    body: Option<&LoweredBody>,
    inputs: &LowerInputs,
    layout: &InternerLayout<'_>,
) -> TypeSize {
    match body {
        Some(LoweredBody::Floor(floor)) => {
            ck_lower::arena::frame_alloc_footprint_with(floor, layout, inputs.arena_alloc)
        }
        Some(LoweredBody::Unlowerable(what)) => {
            TypeSize::unbounded_component("<body>", what, UnboundedReason::UnlowerableBody)
        }
        // No body at all (a header signature) allocates nothing, and that is a
        // measurement, not a gap.
        None => TypeSize::default(),
    }
}
