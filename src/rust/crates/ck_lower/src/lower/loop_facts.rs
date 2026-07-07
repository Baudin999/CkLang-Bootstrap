//! The MA1.2 loop-bound fact table — the driver-settled target the `while<N>`
//! desugaring calls when the declared bound is passed at runtime.
//!
//! The bounded-everything family's uniform rule (`plan.md` §4,
//! `docs/decisions/decisions-scheduler-model.md` "Loops"): a declared bound is ENFORCED —
//! `rec<N>` → `StackOverflow`, the arena → `OutOfMemory::Exhausted`, `while<N>`
//! → `IterationBound::Exceeded`. The raise itself is REAL CkLang — the live
//! stdlib's `Bounds::exceeded` (`Panic::raise(IterationBound::Exceeded, …)`)
//! — and the pass merely injects an ordinary cross-module `Call` on it (the
//! `Alloc` → `Call(Arena::alloc)` precedent; nothing invented in Rust).
//!
//! **Inert** (unarmed — a closure without the live `Bounds.ck`, or a
//! pre-armed unit test that did not arm it): a loop cannot lower — the pass
//! errors honestly (`LowerError::LoopUnsupported`) rather than emitting an
//! unenforced bound, which would let `while<8> true { }` spin (the exact CPU
//! burn the scheduler decision bans).

use ck_hir::FnId;

/// The driver-settled loop-bound facts: the CkLang `Bounds::exceeded` fn the
/// `while<N>` guard calls when the bound is passed.
#[derive(Debug, Default, Clone, Copy)]
pub struct LoopFacts {
    exceeded: Option<FnId>,
}

impl LoopFacts {
    /// An inert table — loops error honestly rather than lower unenforced.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An armed table: the `while<N>` guard's exceeded path calls the CkLang
    /// `Bounds::exceeded` fn `exceeded`.
    #[must_use]
    pub fn armed(exceeded: FnId) -> Self {
        Self {
            exceeded: Some(exceeded),
        }
    }

    /// The `Bounds::exceeded` [`FnId`] the guard calls, if armed.
    #[must_use]
    pub fn exceeded_target(&self) -> Option<FnId> {
        self.exceeded
    }
}
