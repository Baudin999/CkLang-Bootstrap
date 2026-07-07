//! The driver-settled **scheduler facts** the pass consumes (`MA3c-2b`) —
//! the special-form channel beside [`super::supervisor_facts`]'s four.
//!
//! `Scheduler.ck` is real CkLang — the kernel POLICY (drain order, the
//! per-dispatch arena reset, the park, drain-exit) is ordinary code in its
//! `step` — but ONE operation cannot be spelled in the surface: the **kernel
//! cycle's unbounded back-edge**. Every CkLang loop carries a declared bound
//! (`while<N>`, `rec<N>` — the bounded-everything lock); indefinite execution
//! lives in exactly one place, the scheduler's park, and the cycle that
//! returns to that park is the one sanctioned indefinite form
//! (`docs/decisions/decisions-scheduler-model.md` · "The scheduler is an actor": the ISA
//! grows 22 → 23 DELIBERATELY at the kernel slice). `Scheduler::cycle(ctx)`
//! is declared `= intrinsic` and desugared **by the pass** at its call site
//! ([`super::scheduler_lower`]) — the `Supervisor::dispatch` special-form
//! precedent:
//!
//! - `Scheduler::cycle(ctx)` → a Floor-IR loop head with **no bound guard**
//!   whose body is one direct `Call(Scheduler::step, [ctx])` plus the LC10
//!   post-call raise check (a handler crash must break out of the cycle),
//!   branching **back to the head** while `step` returns nonzero and out to
//!   the exit block on 0 (the drain-exit word).
//!
//! Everything the cycle repeats is the CkLang `step`; the leaf holds no
//! policy. The DRIVER locates the two `FnId`s in the live stdlib's
//! `Scheduler` module and threads them into [`crate::lower_body_full`];
//! `ck_lower` only *reads* the table. The inert default leaves the call an
//! ordinary `Call` — which codegen then rejects honestly (no floor symbol
//! backs `cycle`).

use ck_hir::FnId;

/// The driver-settled `MA3c-2b` kernel-cycle targets (see the module docs).
/// Inert ([`None`]s) on every path without the live `Scheduler.ck`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SchedulerFacts {
    cycle: Option<FnId>,
    step: Option<FnId>,
}

impl SchedulerFacts {
    /// An inert table — `Scheduler` calls stay ordinary `Call`s.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An armed table: the located `cycle` leaf and the CkLang `step` its
    /// desugared loop body calls.
    #[must_use]
    pub fn armed(cycle: FnId, step: FnId) -> Self {
        Self {
            cycle: Some(cycle),
            step: Some(step),
        }
    }

    /// The CkLang `step` target when `callee` is the armed `cycle` leaf,
    /// else `None`.
    #[must_use]
    pub fn cycle_step(&self, callee: FnId) -> Option<FnId> {
        (self.cycle == Some(callee)).then_some(self.step?)
    }
}
