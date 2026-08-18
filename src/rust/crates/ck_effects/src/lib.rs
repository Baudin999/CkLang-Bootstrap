#![forbid(unsafe_code)]

//! The **effect graph** — transitive-incursion reachability over the call
//! graph (owner ruling #30, 2026-08-13).
//!
//! # The question this answers
//!
//! **For any frame and any effect: does this frame lie on a path to an
//! incursion of that effect?**
//!
//! It exists because the row law and the threading problem pull in opposite
//! directions. A function's `effect` row equals the effects it incurs
//! **directly**; transitive effects are inferred and never restated
//! (`docs/effect-rows.md`, LOCKED 2026-05-27). So in
//!
//! ```text
//! fn main()  -> Int  { mid(); … }                      // must NOT declare Tally
//! fn mid()   -> Unit { deep(1) }                       // must NOT declare Tally
//! fn deep(n) -> Unit effect Tally { Tally::note(n) }   // declares Tally
//! ```
//!
//! the frames that must *carry* a provider handle are exactly the frames
//! forbidden to *declare* the row. The written rows therefore cannot answer
//! "who is on the path"; only a graph can, and this is it.
//!
//! # Two consumers, one law, biased to neither
//!
//! Ruling #30 made this its own slice precisely so it is not shaped by whoever
//! builds first:
//!
//! - **E0413 / the over-declaration check** compares a written row against
//!   what the body incurs **directly** — [`EffectGraph::direct_effects`].
//! - **3b's provider threading** asks which frames must carry a handle — the
//!   **transitive** question, [`EffectGraph::reaches`].
//!
//! Both halves are first-class and neither is derived from the other at the
//! call site: `direct` is kept after the fixpoint runs rather than being
//! recomputed or discarded, so a consumer never has to reconstruct it.
//! (`permits`-budget checking and higher-order effect polymorphism are queued
//! behind those two and read the same surface.)
//!
//! # What this crate deliberately does NOT do
//!
//! It computes and answers. **Nothing refuses because of it** — no diagnostic,
//! no row checking, no threading. Enforcement is the consumers' slice. It also
//! holds no opinion on *row semantics*: see "Where the row law stops and this
//! graph starts" below.
//!
//! # The input is abstract — the DI-at-check precedent
//!
//! The graph never walks an IR. It takes `(FnId, FrameFacts)` pairs, exactly as
//! `ck_driver::dispatch::resolve_ops` takes `(OpId, Span)` pairs: the emit path
//! can feed it from lowered Floor IR because that is what it has, and the check
//! path from resolved HIR because `ckc check` never lowers — *two callers of
//! one law, never two laws*. That is also why this crate depends only on
//! `ck_hir` (ids) and not on the driver or the lowering: the dependency
//! direction is architecture-gated (R1), and a graph that reached for
//! `user_callees` would invert it.
//!
//! # Where the row law stops and this graph starts
//!
//! Three constructs look like they need a ruling before the fixpoint can run.
//! None does, and the reason is the same each time: **this graph answers
//! reachability over call edges; row *semantics* belong to the consumer.**
//!
//! - **Traps.** `docs/effect-rows.md` carries `[PROPOSED — trap does not
//!   discharge the row]`. Unruled — but a trapped effect is still *incurred*:
//!   the outside was touched and the error caught. So the frame does lie on a
//!   path to an incursion either way, and [`reaches`](EffectGraph::reaches) is
//!   unaffected by how that ruling lands. If trapping ever *does* discharge a
//!   row, that is a subtraction the row checker applies to its own answer, not
//!   a change to reachability.
//! - **Actors' `receive`.** Send is enqueue; the tick is dispatch, and the two
//!   are decoupled (`docs/actors.md`). A `send` is therefore not a call edge to
//!   the handler — the sender calls the generated `ck_send_*`, which enqueues
//!   and returns. A handler is a fixpoint **root** reached by the runtime, so a
//!   receiver's effects do not flow back to its senders. Nothing here encodes
//!   that: it falls out of the call edges the feeder supplies, which is the
//!   point.
//! - **Generated fns.** `[PROPOSED — generated fns carry computed rows]`:
//!   `ck_start`, `ck_send_*`, mailbox plumbing get their rows by the same
//!   inference as written code, "never by authorship". Uniform treatment IS
//!   that answer, and it is also the only non-special-case option
//!   (`CLAUDE.md` §2 — nothing is special). A generated frame is a frame.
//!
//! # Termination
//!
//! The fixpoint needs no iteration cap, and must not have one: a magic
//! capacity would prove nothing and move the failure (`CLAUDE.md` §1). It
//! terminates by construction — each frame's set only ever grows, the lattice
//! is the finite powerset of the program's declared effects over its finite
//! frame set, so the worklist must drain.

pub mod rows;

use std::collections::{BTreeMap, BTreeSet};

use ck_hir::{EffectId, FnId};

/// An ordered set of effects. `BTreeSet` because `EffectId`'s `Ord` is its
/// dense allocation index — a deterministic key, so every answer this crate
/// gives iterates in one stable order rather than a hash order that varies
/// between runs.
pub type EffectSet = BTreeSet<EffectId>;

/// The empty answer, returned by reference for a frame the graph never saw.
static NO_EFFECTS: EffectSet = BTreeSet::new();

/// The empty callee list, returned by reference for a frame the graph never saw.
static NO_CALLS: BTreeSet<FnId> = BTreeSet::new();

/// One frame's **direct** facts — the fixpoint's whole input for that frame.
///
/// "Direct" is the row law's own word: an operation call `X::op(…)` or a raise
/// of a marker effect, anywhere in the body, at any nesting. Incurrence is
/// syntactic and position-independent — control flow, guards and reachability
/// play no part, because the row answers "can this fn touch X", not "will it
/// this run" (`docs/effect-rows.md`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameFacts {
    /// The effects this body incurs directly.
    pub incurs: EffectSet,
    /// The non-intrinsic functions this body calls directly.
    pub calls: BTreeSet<FnId>,
}

impl FrameFacts {
    /// A frame that incurs nothing and calls nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from iterators, the shape a feeder walking an IR produces.
    #[must_use]
    pub fn from_parts(
        incurs: impl IntoIterator<Item = EffectId>,
        calls: impl IntoIterator<Item = FnId>,
    ) -> Self {
        Self {
            incurs: incurs.into_iter().collect(),
            calls: calls.into_iter().collect(),
        }
    }
}

/// The effect graph: every frame's direct and transitive effect sets, plus the
/// call edges they were computed over.
///
/// Built once per compile by [`EffectGraph::build`]; every query is a lookup.
#[derive(Clone, Debug, Default)]
pub struct EffectGraph {
    /// Per frame, the effects its own body incurs — the row law's "direct".
    direct: BTreeMap<FnId, EffectSet>,
    /// Per frame, `direct` ∪ the union of its callees' totals — the fixpoint's
    /// result.
    total: BTreeMap<FnId, EffectSet>,
    /// The call edges the fixpoint ran over, kept so a consumer can explain an
    /// answer (which callee carries the effect) without a second walk.
    calls: BTreeMap<FnId, BTreeSet<FnId>>,
}

impl EffectGraph {
    /// Run the fixpoint over `frames` and return the graph.
    ///
    /// A callee named by a `calls` edge but never itself supplied as a frame
    /// contributes the empty set — the honest reading, and the one intrinsic
    /// leaves need: a floor leaf incurs nothing *as a leaf*, because an effect
    /// is a CkLang-level declaration. A duplicate `FnId` in the input replaces
    /// the earlier facts rather than merging them, so a feeder cannot half-fill
    /// a frame by accident.
    #[must_use]
    pub fn build(frames: impl IntoIterator<Item = (FnId, FrameFacts)>) -> Self {
        let mut direct = BTreeMap::new();
        let mut calls = BTreeMap::new();
        for (id, facts) in frames {
            direct.insert(id, facts.incurs);
            calls.insert(id, facts.calls);
        }
        let total = solve(&direct, &calls);
        Self {
            direct,
            total,
            calls,
        }
    }

    // ---- the direct half — what a written row must equal (E0413's input) ----

    /// The effects `f`'s own body incurs directly. Empty for an unknown frame.
    ///
    /// This is the set the locked two-sided row law compares a written row
    /// against: equal is correct, missing is E0413, extra is the reserved
    /// over-declaration code. This crate performs neither comparison.
    #[must_use]
    pub fn direct_effects(&self, f: FnId) -> &EffectSet {
        self.direct.get(&f).unwrap_or(&NO_EFFECTS)
    }

    /// Whether `f`'s own body incurs `e` directly.
    #[must_use]
    pub fn incurs_directly(&self, f: FnId, e: EffectId) -> bool {
        self.direct_effects(f).contains(&e)
    }

    // ---- the transitive half — who is on the path (3b's input) ----

    /// Every effect reachable from `f`: its own incursions plus those of
    /// everything it can call, transitively. Empty for an unknown frame.
    #[must_use]
    pub fn effects(&self, f: FnId) -> &EffectSet {
        self.total.get(&f).unwrap_or(&NO_EFFECTS)
    }

    /// **The graph's headline question.** Does `f` lie on a path to an
    /// incursion of `e` — whether in its own body or in anything it calls?
    ///
    /// This is what decides whether a frame must carry a provider handle: a
    /// frame that cannot reach an incursion has nothing to thread.
    #[must_use]
    pub fn reaches(&self, f: FnId, e: EffectId) -> bool {
        self.effects(f).contains(&e)
    }

    /// Whether `f` reaches `e` only through a callee — it is on the path but
    /// does not itself incur it. These are exactly the frames the row law
    /// forbids to declare `e` while 3b must still thread a handle through
    /// them, which is the whole reason this crate exists.
    #[must_use]
    pub fn carries_only(&self, f: FnId, e: EffectId) -> bool {
        self.reaches(f, e) && !self.incurs_directly(f, e)
    }

    /// Every frame that reaches `e`, in `FnId` order.
    pub fn frames_reaching(&self, e: EffectId) -> impl Iterator<Item = FnId> + '_ {
        self.total
            .iter()
            .filter(move |(_, set)| set.contains(&e))
            .map(|(id, _)| *id)
    }

    // ---- shared ----

    /// The direct callees recorded for `f`. Empty for an unknown frame.
    #[must_use]
    pub fn callees(&self, f: FnId) -> &BTreeSet<FnId> {
        self.calls.get(&f).unwrap_or(&NO_CALLS)
    }

    /// Every frame the graph was built over, in `FnId` order.
    pub fn frames(&self) -> impl Iterator<Item = FnId> + '_ {
        self.direct.keys().copied()
    }

    /// How many frames the graph holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.direct.len()
    }

    /// Whether the graph holds no frames at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.direct.is_empty()
    }
}

/// The fixpoint: `total[f] = direct[f] ∪ ⋃ total[callee]`, iterated to
/// stability over a worklist seeded with every frame.
///
/// Cycles (self- and mutual recursion) need no special case: a frame is only
/// re-queued when a callee's set actually grew, and growth is bounded by the
/// finite effect set, so a cycle settles instead of spinning.
fn solve(
    direct: &BTreeMap<FnId, EffectSet>,
    calls: &BTreeMap<FnId, BTreeSet<FnId>>,
) -> BTreeMap<FnId, EffectSet> {
    // Reverse edges: when `f`'s set grows, only its callers can change.
    let mut callers: BTreeMap<FnId, BTreeSet<FnId>> = BTreeMap::new();
    for (caller, callees) in calls {
        for callee in callees {
            callers.entry(*callee).or_default().insert(*caller);
        }
    }

    let mut total = direct.clone();
    let mut worklist: Vec<FnId> = direct.keys().copied().collect();
    while let Some(f) = worklist.pop() {
        let mut grew = false;
        let mut merged = total.get(&f).cloned().unwrap_or_default();
        for callee in calls.get(&f).unwrap_or(&NO_CALLS) {
            if let Some(callee_set) = total.get(callee) {
                for e in callee_set {
                    grew |= merged.insert(*e);
                }
            }
        }
        if grew {
            total.insert(f, merged);
            if let Some(cs) = callers.get(&f) {
                worklist.extend(cs.iter().copied());
            }
        }
    }
    total
}

#[cfg(test)]
mod tests;
