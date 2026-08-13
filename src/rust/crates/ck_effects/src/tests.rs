//! What the effect graph answers, pinned.
//!
//! **These are the slice's observable, and that is a deliberate interim.** The
//! capability matrix declares what the front end says (`typecheck:`), where
//! lowering or codegen stopped, or what a run did — and this slice lands *no*
//! enforcement by ruling #30, so the graph emits no diagnostic and changes no
//! emitted code. There is consequently nothing for a `.cktest` cell to observe:
//! no `ckc` query verb exposes it (there is none — `sizes` is the only report
//! command, and adding one would be surface with no consumer), and the meta
//! stream carries runtime events, not compile-time analyses. So the graph's
//! behaviour is pinned here, at unit level, until the first consumer gives it a
//! reachable surface — E0413's diagnostics, which ARE `typecheck:` cells.
//!
//! Ids are built directly (`FnId(n)` / `EffectId(n)`) rather than through an
//! `Interner`: the graph is a pure function of ids and edges, and feeding it
//! literals is what keeps these tests about the fixpoint instead of about
//! resolution.

use super::{EffectGraph, FrameFacts};
use ck_hir::{EffectId, FnId};

/// `main → mid → deep`, where only `deep` incurs `Tally` — the exact shape from
/// the crate docs, and the one the row law makes unanswerable from written
/// rows. `mid` and `main` must NOT declare `Tally`, yet both must carry a
/// handle to it.
fn chain() -> (EffectGraph, FnId, FnId, FnId, EffectId) {
    let (main, mid, deep) = (FnId(1), FnId(2), FnId(3));
    let tally = EffectId(10);
    let g = EffectGraph::build([
        (main, FrameFacts::from_parts([], [mid])),
        (mid, FrameFacts::from_parts([], [deep])),
        (deep, FrameFacts::from_parts([tally], [])),
    ]);
    (g, main, mid, deep, tally)
}

#[test]
fn transitive_incursion_reaches_every_frame_on_the_path() {
    let (g, main, mid, deep, tally) = chain();
    assert!(g.reaches(deep, tally), "the incurring frame reaches it");
    assert!(g.reaches(mid, tally), "one hop up");
    assert!(g.reaches(main, tally), "two hops up — the whole point");
}

#[test]
fn direct_and_transitive_are_separate_answers() {
    let (g, main, mid, deep, tally) = chain();
    // The row law's half: only `deep` may declare `Tally`.
    assert!(g.incurs_directly(deep, tally));
    assert!(!g.incurs_directly(mid, tally));
    assert!(!g.incurs_directly(main, tally));
    // 3b's half: all three are on the path.
    assert_eq!(g.effects(main).len(), 1);
    assert!(g.direct_effects(main).is_empty());
}

#[test]
fn carries_only_names_the_frames_that_thread_without_declaring() {
    let (g, main, mid, deep, tally) = chain();
    // Exactly the frames forbidden to declare the row but obliged to carry it.
    assert!(g.carries_only(main, tally));
    assert!(g.carries_only(mid, tally));
    assert!(
        !g.carries_only(deep, tally),
        "deep declares it, so it is not a carrier only"
    );
}

#[test]
fn frames_reaching_lists_the_carriers_in_id_order() {
    let (g, main, mid, deep, tally) = chain();
    let reaching: Vec<FnId> = g.frames_reaching(tally).collect();
    assert_eq!(reaching, vec![main, mid, deep]);
}

#[test]
fn an_unrelated_effect_reaches_nobody() {
    let (g, main, _, _, _) = chain();
    let unrelated = EffectId(99);
    assert!(!g.reaches(main, unrelated));
    assert_eq!(g.frames_reaching(unrelated).count(), 0);
}

#[test]
fn effects_union_across_a_diamond_without_double_counting() {
    let (top, left, right, shared) = (FnId(1), FnId(2), FnId(3), FnId(4));
    let (log, panic) = (EffectId(10), EffectId(11));
    let g = EffectGraph::build([
        (top, FrameFacts::from_parts([], [left, right])),
        (left, FrameFacts::from_parts([log], [shared])),
        (right, FrameFacts::from_parts([panic], [shared])),
        (shared, FrameFacts::from_parts([], [])),
    ]);
    let both: Vec<EffectId> = g.effects(top).iter().copied().collect();
    assert_eq!(both, vec![log, panic]);
    assert!(
        g.effects(shared).is_empty(),
        "a leaf reached twice still incurs nothing"
    );
}

#[test]
fn mutual_recursion_settles_instead_of_spinning() {
    let (is_even, is_odd) = (FnId(1), FnId(2));
    let log = EffectId(10);
    let g = EffectGraph::build([
        (is_even, FrameFacts::from_parts([log], [is_odd])),
        (is_odd, FrameFacts::from_parts([], [is_even])),
    ]);
    assert!(g.reaches(is_even, log));
    assert!(
        g.reaches(is_odd, log),
        "the effect flows back around the cycle"
    );
    assert!(!g.incurs_directly(is_odd, log));
}

#[test]
fn self_recursion_settles() {
    let f = FnId(1);
    let log = EffectId(10);
    let g = EffectGraph::build([(f, FrameFacts::from_parts([log], [f]))]);
    assert!(g.reaches(f, log));
    assert_eq!(g.effects(f).len(), 1);
}

#[test]
fn a_callee_with_no_facts_contributes_nothing() {
    // The intrinsic case: a floor leaf is called but supplied as no frame. It
    // incurs nothing AS A LEAF — an effect is a CkLang-level declaration.
    let (caller, leaf) = (FnId(1), FnId(2));
    let g = EffectGraph::build([(caller, FrameFacts::from_parts([], [leaf]))]);
    assert!(g.effects(caller).is_empty());
    assert!(
        g.effects(leaf).is_empty(),
        "an unknown frame answers empty, never panics"
    );
    assert!(g.callees(leaf).is_empty());
}

#[test]
fn a_send_is_not_an_edge_to_the_handler() {
    // Send is enqueue; the tick is dispatch, and the two are decoupled
    // (docs/actors.md). The sender calls the generated `ck_send_*`, which
    // enqueues and returns — it does NOT call the handler. So a receive
    // handler is a fixpoint ROOT and its effects do not flow back to senders.
    // Nothing in the crate encodes this; it falls out of the edges supplied.
    let (spawn, ck_send, handler) = (FnId(1), FnId(2), FnId(3));
    let log = EffectId(10);
    let g = EffectGraph::build([
        (spawn, FrameFacts::from_parts([], [ck_send])),
        (ck_send, FrameFacts::from_parts([], [])),
        (handler, FrameFacts::from_parts([log], [])),
    ]);
    assert!(g.reaches(handler, log), "the handler incurs it");
    assert!(
        !g.reaches(spawn, log),
        "the sender does not — no rendezvous, no edge"
    );
}

#[test]
fn a_generated_frame_is_an_ordinary_frame() {
    // `[PROPOSED — generated fns carry computed rows]`: rows by inference,
    // never by authorship. Uniform treatment IS that answer — a generated
    // `ck_start` that incurs an effect propagates like any other frame.
    let (entry, ck_start) = (FnId(1), FnId(2));
    let meta = EffectId(10);
    let g = EffectGraph::build([
        (entry, FrameFacts::from_parts([], [ck_start])),
        (ck_start, FrameFacts::from_parts([meta], [])),
    ]);
    assert!(g.reaches(entry, meta));
}

#[test]
fn duplicate_frame_facts_replace_rather_than_merge() {
    let f = FnId(1);
    let (a, b) = (EffectId(10), EffectId(11));
    let g = EffectGraph::build([
        (f, FrameFacts::from_parts([a], [])),
        (f, FrameFacts::from_parts([b], [])),
    ]);
    let got: Vec<EffectId> = g.direct_effects(f).iter().copied().collect();
    assert_eq!(got, vec![b], "the later facts win whole; halves never mix");
}

#[test]
fn an_empty_graph_answers_without_panicking() {
    let g = EffectGraph::build([]);
    assert!(g.is_empty());
    assert_eq!(g.len(), 0);
    assert!(!g.reaches(FnId(1), EffectId(1)));
    assert_eq!(g.frames().count(), 0);
}

#[test]
fn frames_and_answers_iterate_in_a_stable_order() {
    // Determinism is the project's law, so the answer surface must not hand
    // back a hash order. Built deliberately out of id order.
    let g = EffectGraph::build([
        (
            FnId(3),
            FrameFacts::from_parts([EffectId(30), EffectId(10)], []),
        ),
        (FnId(1), FrameFacts::from_parts([], [FnId(3)])),
        (FnId(2), FrameFacts::from_parts([], [])),
    ]);
    assert_eq!(
        g.frames().collect::<Vec<_>>(),
        vec![FnId(1), FnId(2), FnId(3)]
    );
    let effects: Vec<EffectId> = g.effects(FnId(1)).iter().copied().collect();
    assert_eq!(effects, vec![EffectId(10), EffectId(30)]);
}

#[test]
fn a_long_chain_propagates_end_to_end() {
    // Depth is not a special case: the fixpoint is not depth-bounded, and a
    // bound would be a magic capacity (CLAUDE.md §1).
    let deep_effect = EffectId(1);
    let n = 200u32;
    let mut frames: Vec<(FnId, FrameFacts)> = (1..n)
        .map(|i| (FnId(i), FrameFacts::from_parts([], [FnId(i + 1)])))
        .collect();
    frames.push((FnId(n), FrameFacts::from_parts([deep_effect], [])));
    let g = EffectGraph::build(frames);
    assert!(g.reaches(FnId(1), deep_effect));
    assert_eq!(g.frames_reaching(deep_effect).count(), n as usize);
}
