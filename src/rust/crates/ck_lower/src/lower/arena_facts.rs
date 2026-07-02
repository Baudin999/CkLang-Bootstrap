//! The driver-settled **arena facts** the pass consumes (FS5-Arena) — the
//! alloc-retarget channel beside [`super::stamps`]'s generic channel.
//!
//! On the freestanding `fn main` path the compiler's arena allocation no
//! longer bottoms out in the Rust `ck_rt_alloc` leaf: the DRIVER locates the
//! live stdlib's CkLang `Arena::alloc(arena, bytes)` (the `Arena` module —
//! the seam condition is the closure shipping the live `Arena.ck`) and
//! threads its [`FnId`] into [`crate::lower_body_full`] — `ck_lower` must not
//! depend on `ck_resolve` / the interner, so it only *reads* the table. An
//! armed table makes the pass desugar every arena allocation into an ordinary
//! `Call` on `Arena::alloc` over the current-arena cell
//! ([`crate::arena_cell`]), followed by the LC10 post-call raise check —
//! `Arena::alloc`'s OOM is a REAL raise, observed like any other.
//!
//! The inert default keeps the pre-FS5 shape: the pass emits the
//! [`crate::floor_ir::ExprKind::Alloc`] node and codegen keeps the
//! [`ExprKind::Alloc`] node codegen rejects honestly (FS8: no `ck_rt_alloc`).

use ck_hir::FnId;

/// The driver-settled arena-allocation target for one body (see the module
/// docs). Inert ([`None`]) only when the closure lacks the live `Arena.ck`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ArenaFacts {
    alloc: Option<FnId>,
}

impl ArenaFacts {
    /// An inert table — allocations keep the `ExprKind::Alloc` node.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An armed table: every arena allocation retargets to a `Call` on the
    /// CkLang `Arena::alloc` fn `alloc`.
    #[must_use]
    pub fn armed(alloc: FnId) -> Self {
        Self { alloc: Some(alloc) }
    }

    /// The `Arena::alloc` [`FnId`] allocations retarget to, if armed.
    #[must_use]
    pub fn alloc_target(&self) -> Option<FnId> {
        self.alloc
    }
}
