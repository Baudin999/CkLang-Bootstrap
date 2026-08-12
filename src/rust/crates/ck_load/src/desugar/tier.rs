//! The **purity tier** of one `receive` handler (owner decision D6) — the
//! classification half of T15, computed at desugar time off the analysis the
//! §2a receiver rule already runs.
//!
//! The tier is **derived, never declared**: there is no surface for it, and
//! nothing an author writes names one. It is metadata about a handler, reported
//! by `ckc sizes` on that handler's mailbox line
//! (`ck_driver::compile::sizes::decls`), and it changes no generated signature —
//! a `receive` is emitted as `impl Receive<T, M> { fn receive(c: T, …) }`
//! whatever its tier, because `c: T` IS the dispatch ABI.
//!
//! # The rule, in the order D6 states it
//!
//! 1. **`Pure`** — the handler transitively touches NO actor-scope binding AND
//!    is transitively effect-free. Both halves are required: a handler that
//!    touches no state but reaches an `effect` row is not order-free, because
//!    its output is observable.
//! 2. **`Mutating`** — the handler transitively MUTATES actor state. `with mut`
//!    is CkLang's single mutation operator
//!    ([syntax.md](../../../../../docs/syntax.md#mutation-with-and-with-mut)),
//!    so this is a CST question with a definite answer: a [`WithMutExpr`] whose
//!    target reaches an actor-scope binding (or `self`, which IS the receiver).
//!    `stop()` counts as a mutation — `Actor::stop(c)` deregisters the instance
//!    and munmaps the region the state *is*, the terminal write.
//! 3. **`Reading`** — everything else. It is the residue by construction, which
//!    is what makes the three tiers total: a handler that reads state and does
//!    not write it lands here, and so does the one shape D6's prose does not
//!    name — no state access at all, but a non-empty effect row.
//!
//! # How each half is closed
//!
//! **State** closes over the actor's helper call graph, exactly as `takes_c`
//! does (`super::rewrite::close_over_calls`), and that closure is COMPLETE:
//! actor state is a value reached only through the receiver `c`, and `c` is
//! threaded only into this actor's own helpers, so no call the analysis cannot
//! see could touch it. Shadowing is not modelled — a local `let mut` sharing a
//! binding's name over-approximates toward `Mutating`, the conservative
//! direction (today every handler is dispatched as a mutator, so an
//! over-approximation is exactly today's behaviour).
//!
//! **Effects** close over the same graph, and they must: a written `effect` row
//! names only the effects a body incurs **directly**, and transitive effects are
//! inferred, never restated
//! ([effect-rows.md](../../../../../docs/effect-rows.md)). Probed at
//! `receive_recurs`: dropping `effect Log` from `receive<Tick>` and from `step`,
//! leaving it only on `settle` where `Log::info` is actually called, still
//! checks clean — so reading the receive's own row alone would call that
//! handler pure. The closure is bounded by what the page-local desugar can see:
//! the receive's own row plus the rows of the actor helpers it transitively
//! calls. A callee OUTSIDE the actor carries its effects invisibly, because the
//! effect-graph stage that would close the whole program is not scaffolded
//! (`effect-rows.md` · Stage and scope); when it lands, the closure widens
//! there rather than here.

use super::ReceiveParts;
use super::rewrite::TouchCx;

#[cfg(test)]
#[path = "tier_tests.rs"]
mod tests;

/// One `receive` handler's purity tier (owner decision D6). Ordered by
/// restriction: `Pure` < `Reading` < `Mutating`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReceiveTier {
    /// No actor-scope access and no effect anywhere in its reach — need not
    /// wait, and may be dispatched unordered.
    Pure,
    /// Does not write actor state. Reads it, or reaches an effect, or both.
    Reading,
    /// Writes actor state — `with mut` on a binding, or `stop()`. Exclusive.
    Mutating,
}

impl ReceiveTier {
    /// The tier's report spelling — what `ckc sizes` prints on the handler's
    /// mailbox line.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pure => "pure",
            Self::Reading => "reading",
            Self::Mutating => "mutating",
        }
    }
}

/// Classify one `receive` slot. `cx`'s per-helper facts are ALREADY closed over
/// the helper call graph, so one hop from the handler's own body is the whole
/// transitive answer.
pub(super) fn receive_tier(cx: &TouchCx, src: &str, r: &ReceiveParts<'_>) -> ReceiveTier {
    let facts = cx.probe_body(src, r.body);
    let touches = facts.touches || facts.called.iter().any(|h| cx.takes_c(h));
    let mutates = facts.mutates || facts.called.iter().any(|h| cx.mutates(h));
    let effectful = r.declares_effect || facts.called.iter().any(|h| cx.effectful(h));
    if !touches && !effectful {
        ReceiveTier::Pure
    } else if mutates {
        ReceiveTier::Mutating
    } else {
        ReceiveTier::Reading
    }
}
