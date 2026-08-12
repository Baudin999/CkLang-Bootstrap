//! The [`Body`] builder — split out of [`super`] (the Floor IR node
//! definitions) to keep the IR file under the per-crate file-LoC cap (R3).

use std::collections::HashMap;

use ck_hir::{LeafReprs, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::layout::RecordLayouts;

use super::{BlockData, BlockId, Body, Expr, ExprId, ExprKind, Stmt, Terminator};

/// Builds a [`Body`]'s expression arena, CFG, and type side-table during
/// lowering: allocate child nodes first, then their parent; create blocks, push
/// statements, and terminate each; then [`finish`](BodyBuilder::finish). The
/// builder creates the entry block itself, so a fresh builder is immediately
/// usable with [`BodyBuilder::entry`].
#[derive(Debug)]
pub struct BodyBuilder {
    exprs: Vec<Expr>,
    blocks: Vec<DraftBlock>,
    types: HashMap<ExprId, Ty>,
    alloc_factors: HashMap<ExprId, u64>,
    /// The settled scalar-leaf snapshot the finished [`Body`] carries (see
    /// [`BodyBuilder::set_leaf_reprs`]). Empty until set — an empty snapshot
    /// classifies no leaf, the honest degradation of an unsettled build.
    leafs: LeafReprs,
    /// The record value-type ABI snapshot the finished [`Body`] carries (FC-a,
    /// [`BodyBuilder::set_record_layouts`]). Empty until set — an empty table
    /// resolves no record layout, the honest degradation of an unsettled build.
    record_layouts: RecordLayouts,
    /// The well-known `String` / `EmptyString` ids (values V4,
    /// [`BodyBuilder::set_string_ids`]). `(None, None)` until set — no id then
    /// matches, the honest degradation of an unsettled build.
    string_ids: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
    list_id: Option<ck_hir::TypeId>,
}

/// A block under construction: its terminator is absent until
/// [`BodyBuilder::terminate`] sets it (exactly once).
#[derive(Debug)]
struct DraftBlock {
    params: Vec<LocalId>,
    stmts: Vec<Stmt>,
    terminator: Option<Terminator>,
    span: Span,
}

impl BodyBuilder {
    /// A fresh builder with its entry block created (spanned `entry_span` — the
    /// body's root span).
    #[must_use]
    pub fn new(entry_span: Span) -> Self {
        let mut b = Self {
            exprs: Vec::new(),
            blocks: Vec::new(),
            types: HashMap::new(),
            alloc_factors: HashMap::new(),
            leafs: LeafReprs::default(),
            record_layouts: RecordLayouts::default(),
            string_ids: (None, None),
            list_id: None,
        };
        let _ = b.create_block(entry_span);
        b
    }

    /// The entry block's id (always the first block).
    #[must_use]
    pub const fn entry(&self) -> BlockId {
        BlockId(0)
    }

    /// Allocate an expression node, returning its [`ExprId`].
    ///
    /// # Panics
    /// Panics if the expression id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc(&mut self, kind: ExprKind, span: Span) -> ExprId {
        let id = ExprId(
            u32::try_from(self.exprs.len()).expect("ck_lower: ExprId space exhausted (> u32::MAX)"),
        );
        self.exprs.push(Expr { kind, span });
        id
    }

    /// Allocate a program-global cell's base-address node
    /// ([`ExprKind::CellBase`]) for the cell law `(symbol, size)` — the one
    /// generic constructor the raise/arena/test cell passes share.
    #[must_use]
    pub fn cell_base(&mut self, symbol: &'static str, size: u32, span: Span) -> ExprId {
        self.alloc(ExprKind::CellBase { symbol, size }, span)
    }

    /// The already-allocated expression node behind `id` — the pass reads
    /// lowered field values back to plan a record layout mid-lowering (LC3,
    /// [`crate::layout`]).
    ///
    /// # Panics
    /// Panics if `id` was not allocated by this builder.
    #[must_use]
    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs[id.0 as usize]
    }

    /// Record the computed type of an already-allocated node into the body's
    /// type side-table.
    pub fn record_type(&mut self, id: ExprId, ty: Ty) {
        self.types.insert(id, ty);
    }

    /// Install the settled scalar-leaf snapshot (`slice_primitives` Step 3 —
    /// the driver settles it off the interner; the pass copies it from the
    /// checker's `TypeckResults`). The finished [`Body`] carries it, so every
    /// downstream scalar→Cranelift decision reads the repr by `TypeId`.
    pub fn set_leaf_reprs(&mut self, leafs: LeafReprs) {
        self.leafs = leafs;
    }

    /// The settled scalar-leaf snapshot (empty until
    /// [`Self::set_leaf_reprs`]).
    #[must_use]
    pub const fn leaf_reprs(&self) -> &LeafReprs {
        &self.leafs
    }

    /// Install the record value-type ABI snapshot (FC-a — the driver settles it
    /// off the interner + field types). The finished [`Body`] carries it, so
    /// codegen reads each record's flattened crossing shape by `TypeId`.
    pub fn set_record_layouts(&mut self, record_layouts: RecordLayouts) {
        self.record_layouts = record_layouts;
    }

    /// The record value-type ABI snapshot (empty until
    /// [`Self::set_record_layouts`]).
    #[must_use]
    pub const fn record_layouts(&self) -> &RecordLayouts {
        &self.record_layouts
    }

    /// Install the well-known `String` / `EmptyString` ids (values V4 — the
    /// driver reads them off the interner). The finished [`Body`] carries them,
    /// so `ck_lower`/codegen recognize the two-word handle by id, never by name.
    pub fn set_string_ids(&mut self, ids: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>)) {
        self.string_ids = ids;
    }

    /// The well-known `String` / `EmptyString` ids (`(None, None)` until
    /// [`Self::set_string_ids`]).
    #[must_use]
    pub const fn string_ids(&self) -> (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>) {
        self.string_ids
    }

    /// Install the well-known `List` id (the driver reads it off the interner,
    /// exactly as it does the `String` pair above).
    pub fn set_list_id(&mut self, id: Option<ck_hir::TypeId>) {
        self.list_id = id;
    }

    /// The well-known `List` id (`None` until [`Self::set_list_id`]).
    #[must_use]
    pub const fn list_id(&self) -> Option<ck_hir::TypeId> {
        self.list_id
    }

    /// Whether `ty` is a `String<N>` or `EmptyString` value — the id-keyed
    /// recognition (values V4) the pass uses in place of the deleted
    /// `Ty::String` / `Ty::EmptyString` variants. Shape by id, never by name.
    #[must_use]
    pub fn is_string_ty(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Nominal { id, .. }
            if Some(*id) == self.string_ids.0 || Some(*id) == self.string_ids.1)
    }

    /// The default `String<64>`-shaped nominal to record on a synthesized
    /// two-word value (the raise error-name / string dummy return). Built bare
    /// from the well-known id — a value-side marker whose repr is node-decided
    /// (a `StrValue` / `Const(Str)` classifies as `Str` by shape); `Ty::Unknown`
    /// when the roster is unloaded (fail-soft).
    #[must_use]
    pub fn string_ty(&self) -> Ty {
        self.string_ids
            .0
            .map_or(Ty::Unknown, |id| Ty::nominal(id, Vec::new()))
    }

    /// The declared `Bool` leaf as a [`Ty`] — what the pass records on a
    /// synthesized condition / comparison result. [`Ty::Unknown`] (fail-soft)
    /// when the snapshot is unsettled.
    #[must_use]
    pub fn bool_ty(&self) -> Ty {
        self.leafs
            .bool_leaf()
            .map_or(Ty::Unknown, |id| Ty::nominal(id, Vec::new()))
    }

    /// The declared default-int (`i64`) leaf as a [`Ty`] — what the pass
    /// records on a synthesized tag / offset word. [`Ty::Unknown`] (fail-soft)
    /// when the snapshot is unsettled.
    #[must_use]
    pub fn int_ty(&self) -> Ty {
        self.leafs
            .default_int_leaf()
            .map_or(Ty::Unknown, |id| Ty::nominal(id, Vec::new()))
    }

    /// The type recorded for `id` so far, if any — the LC1 enrichment the
    /// layout classifier reads mid-lowering (LC3).
    #[must_use]
    pub fn type_of(&self, id: ExprId) -> Option<&Ty> {
        self.types.get(&id)
    }

    /// Create a new, empty, unterminated block spanned `span`.
    ///
    /// # Panics
    /// Panics if the block id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn create_block(&mut self, span: Span) -> BlockId {
        let id = BlockId(
            u32::try_from(self.blocks.len())
                .expect("ck_lower: BlockId space exhausted (> u32::MAX)"),
        );
        self.blocks.push(DraftBlock {
            params: Vec::new(),
            stmts: Vec::new(),
            terminator: None,
            span,
        });
        id
    }

    /// Append a block parameter (a synthetic local) to `block`.
    ///
    /// # Panics
    /// Panics if `block` was not created by this builder.
    pub fn add_param(&mut self, block: BlockId, local: LocalId) {
        self.blocks[block.0 as usize].params.push(local);
    }

    /// Append a statement to `block`.
    ///
    /// # Panics
    /// Panics if `block` was not created by this builder or is already
    /// terminated (statements never follow a terminator).
    pub fn push_stmt(&mut self, block: BlockId, stmt: Stmt) {
        let draft = &mut self.blocks[block.0 as usize];
        assert!(
            draft.terminator.is_none(),
            "ck_lower: statement pushed after a block terminator"
        );
        draft.stmts.push(stmt);
    }

    /// Set `block`'s terminator (exactly once).
    ///
    /// # Panics
    /// Panics if `block` was not created by this builder or is already
    /// terminated.
    pub fn terminate(&mut self, block: BlockId, terminator: Terminator) {
        let draft = &mut self.blocks[block.0 as usize];
        assert!(
            draft.terminator.is_none(),
            "ck_lower: block terminated twice"
        );
        draft.terminator = Some(terminator);
    }

    /// Whether `block` already has a terminator.
    #[must_use]
    pub fn is_terminated(&self, block: BlockId) -> bool {
        self.blocks[block.0 as usize].terminator.is_some()
    }

    /// Finish the body.
    ///
    /// # Panics
    /// Panics if any block is unterminated — the pass terminates every block it
    /// creates, so an unterminated block is a lowering bug, not a user error.
    #[must_use]
    pub fn finish(self) -> Body {
        let blocks = self
            .blocks
            .into_iter()
            .map(|d| BlockData {
                params: d.params,
                stmts: d.stmts,
                terminator: d.terminator.expect("ck_lower: unterminated Floor IR block"),
                span: d.span,
            })
            .collect();
        Body {
            exprs: self.exprs,
            blocks,
            types: self.types,
            alloc_factors: self.alloc_factors,
            leafs: self.leafs,
            record_layouts: self.record_layouts,
            string_ids: self.string_ids,
            list_id: self.list_id,
        }
    }

    /// Record the loop **allocation factor** for an arena-allocation node
    /// (MA1.2): the product of the enclosing loops' declared bounds — the
    /// worst-case run count the arena-footprint walk prices the site by.
    /// Only factors > 1 are recorded (1 is the default).
    pub fn record_alloc_factor(&mut self, id: ExprId, factor: u64) {
        if factor != 1 {
            self.alloc_factors.insert(id, factor);
        }
    }
}

/// The MA1.2 loop-sizing read side, beside its builder write side so
/// `floor_ir.rs` stays under the R3 cap.
impl super::Body {
    /// The settled scalar-leaf snapshot the body was lowered under — codegen
    /// reads every scalar→Cranelift decision off it, keyed by `TypeId`
    /// (`slice_primitives` Step 3).
    #[must_use]
    pub const fn leaf_reprs(&self) -> &ck_hir::LeafReprs {
        &self.leafs
    }

    /// The record value-type ABI snapshot the body was lowered under (FC-a) —
    /// codegen reads each record's flattened `fn`-boundary word sequence off
    /// it, keyed by `TypeId` (never by name).
    #[must_use]
    pub const fn record_layouts(&self) -> &crate::layout::RecordLayouts {
        &self.record_layouts
    }

    /// The well-known `String` / `EmptyString` ids the body was lowered under
    /// (values V4) — codegen recognizes the two-word handle by id, never by
    /// name.
    #[must_use]
    pub const fn string_ids(&self) -> (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>) {
        self.string_ids
    }

    /// The well-known `List` id the body was lowered under — the pass reads it
    /// to seed a list-typed parameter's element shape.
    #[must_use]
    pub const fn list_id(&self) -> Option<ck_hir::TypeId> {
        self.list_id
    }

    /// The loop **allocation factor** recorded for `id` — how many times the
    /// arena-allocation site runs in the worst case (MA1.2, plan.md §4's
    /// loop-sizing rule): the pass records the product of the enclosing
    /// loops' declared bounds on every arena-allocation node it emits inside
    /// a loop, and the arena-footprint walk prices the site × this factor.
    /// `1` (the default) for a site outside any loop. `FrameAlloc` sites are
    /// never recorded — frame slots reuse ×1 by construction.
    #[must_use]
    pub fn alloc_factor(&self, id: ExprId) -> u64 {
        self.alloc_factors.get(&id).copied().unwrap_or(1)
    }
}
