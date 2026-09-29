//! The `Bounds` fact table — the driver-settled targets the pass calls when a
//! bound is passed at runtime: the MA1.2 `while<N>` iteration bound, and the
//! list index bound (owner ruling, 2026-09-29).
//!
//! The bounded-everything family's uniform rule (`plan.md` §4,
//! `docs/decisions/decisions-scheduler-model.md` "Loops"): a declared bound is ENFORCED —
//! `rec<N>` → `StackOverflow`, the arena → `OutOfMemory::Exhausted`, `while<N>`
//! → `IterationBound::Exceeded`. The list-length ruling joins it: `xs[i]` reads
//! only `i < len` → `IndexBound::ReadPastLength`, `xs[i] with mut v` writes
//! only `i <= len` and `i < size` → `IndexBound::WritePastLength`. Integers
//! join it (V5, rulings R20/R22): an integer operation with no answer at its
//! type → `IntegerBound::Overflow`, a shift amount outside the width →
//! `IntegerBound::ShiftPastWidth`. Each raise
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
/// length or the capacity, and the `IntegerBound` arm is the
/// `Bounds::overflowed` / `Bounds::shifted_past_width` pair the integer guard
/// calls. Each arm is armed on its own, because a closure may declare one data
/// type without the other.
#[derive(Debug, Default, Clone, Copy)]
pub struct BoundsFacts {
    exceeded: Option<FnId>,
    index: Option<(FnId, FnId)>,
    integer: Option<IntegerRaises>,
}

/// The `Bounds` raise the integer guard calls for each refusal.
#[derive(Debug, Clone, Copy)]
pub struct IntegerRaises {
    /// `Bounds::overflowed` — an answer, or a converted value, the type does
    /// not hold.
    pub overflowed: FnId,
    /// `Bounds::shifted_past_width` — a shift amount outside `0..size`.
    pub shifted: FnId,
    /// `Bounds::divided_by_zero` — a division or remainder by zero.
    pub divided_by_zero: FnId,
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

    /// This table with the `IntegerBound` arm armed.
    #[must_use]
    pub fn with_integer_bound(self, raises: IntegerRaises) -> Self {
        Self {
            integer: Some(raises),
            ..self
        }
    }

    /// The `Bounds` raise the integer guard calls for `why`, if armed.
    #[must_use]
    pub fn integer_target(&self, why: ck_hir::IntRefusal) -> Option<FnId> {
        let raises = self.integer?;
        Some(match why {
            ck_hir::IntRefusal::Overflow => raises.overflowed,
            ck_hir::IntRefusal::ShiftPastWidth => raises.shifted,
            ck_hir::IntRefusal::DivideByZero => raises.divided_by_zero,
        })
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
