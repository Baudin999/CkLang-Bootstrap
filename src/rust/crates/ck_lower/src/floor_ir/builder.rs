//! The [`Body`] builder — split out of [`super`] (the Floor IR node
//! definitions) to keep the IR file under the per-crate file-LoC cap (R3).

use std::collections::HashMap;

use ck_hir::LocalId;
use ck_span::Span;
use ck_types::Ty;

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
        }
    }
}
