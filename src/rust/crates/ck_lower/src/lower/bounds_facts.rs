//! The `Bounds` fact table — the driver-settled targets the pass calls when a
//! bound is passed at runtime: the MA1.2 `while<N>` iteration bound, and the
//! list index bound (owner ruling, 2026-09-29).
//!
//! The bounded-everything family's uniform rule (`plan.md` §4,
//! `docs/decisions/decisions-scheduler-model.md` "Loops"): a declared bound is ENFORCED —
//! `rec<N>` → `StackOverflow`, the arena → `OutOfMemory::Exhausted`, `while<N>`
//! → `IterationBound::Exceeded`. The list-length ruling joins it: `xs[i]` reads
//! only `i < len` → `IndexBound::ReadPastLength`, `xs[i] with mut v` writes
//! only `i <= len` and `i < size` → `IndexBound::WritePastLength`. Each raise
//! is REAL CkLang —
//! the live stdlib's `Bounds.ck` fns (`Panic::raise(…)`) — and the pass merely
//! injects an ordinary cross-module `Call` on it (the `Alloc` →
//! `Call(Arena::alloc)` precedent; nothing invented in Rust).
//!
//! **Inert** (unarmed — a closure without the live `Bounds.ck`, or a
//! pre-armed unit test that did not arm it): a loop cannot lower and a list
//! index cannot lower — the pass errors honestly (`LowerError::LoopUnsupported`,
//! `LowerError::IndexUnguarded`) rather than emitting an unenforced bound, which
//! would let `while<8> true { }` spin or `xs[5]` read a slot nobody wrote.

use ck_hir::FnId;

/// The driver-settled bound facts, one arm per `Bounds.ck` data type: the
/// `IterationBound` arm is the `Bounds::exceeded` fn the `while<N>` guard
/// calls when the bound is passed, and the `IndexBound` arm is the
/// `Bounds::read_past_length` / `Bounds::write_past_length` pair the list
/// index guard calls when a read passes the length or a write passes the
/// length or the capacity. Each arm is armed on its own, because a closure
/// may declare one data type without the other.
#[derive(Debug, Default, Clone, Copy)]
pub struct BoundsFacts {
    exceeded: Option<FnId>,
    index: Option<(FnId, FnId)>,
}

impl BoundsFacts {
    /// An inert table — loops and list indexes error honestly rather than
    /// lower unenforced.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// This table with the `IterationBound` arm armed: the `while<N>` guard's
    /// exceeded path calls `exceeded`.
    #[must_use]
    pub fn with_iteration_bound(self, exceeded: FnId) -> Self {
        Self {
            exceeded: Some(exceeded),
            ..self
        }
    }

    /// This table with the `IndexBound` arm armed: a refused read calls
    /// `read`, a refused write calls `write`.
    #[must_use]
    pub fn with_index_bound(self, read: FnId, write: FnId) -> Self {
        Self {
            index: Some((read, write)),
            ..self
        }
    }

    /// The `Bounds::exceeded` [`FnId`] the guard calls, if armed.
    #[must_use]
    pub fn exceeded_target(&self) -> Option<FnId> {
        self.exceeded
    }

    /// The `Bounds::read_past_length` [`FnId`] an index read's guard calls,
    /// if armed.
    #[must_use]
    pub fn read_past_length_target(&self) -> Option<FnId> {
        self.index.map(|(read, _)| read)
    }

    /// The `Bounds::write_past_length` [`FnId`] an index write's guard calls,
    /// if armed.
    #[must_use]
    pub fn write_past_length_target(&self) -> Option<FnId> {
        self.index.map(|(_, write)| write)
    }
}
