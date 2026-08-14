//! FS5.1 assembly tests: the synthetic mailbox / capture factors, the pure
//! deepest-call-chain math (incl. the max-path-vs-sum distinguisher), and the
//! per-actor region composer. Split out of [`super`] to stay under the R3
//! line-count cap; the shared fixtures (`FakeLayout`, `int`, `rec`) live in
//! `super`.

use super::{FakeLayout, int, rec, string_ty, unbounded_string_ty};
use crate::arena_size::{
    CallGraph, Mailbox, TypeSize, UnboundedComponent, UnboundedReason, assemble_arena,
    capture_size, deepest_chain, deepest_chain_depth, deepest_chain_rec, trail_depth,
};

// ---- T6/T8/T9: the mailbox factor — ONE TERM PER `receive` fn, wired from
// the §2a desugar's own rows (the declared `concurrency N` beside that
// receive's own message width) -------------------------------------------

#[test]
fn mailbox_with_no_receives_is_the_honest_zero() {
    // The size law is `Σ over receive fns`, and zero terms is zero bytes —
    // a receive-less actor's page emits no mailbox text at all.
    let mb = Mailbox::from_terms([]);
    assert_eq!(mb, Mailbox::default());
    assert_eq!(mb.bytes(), 0);
}
#[test]
fn one_mailbox_carries_its_own_two_word_header() {
    // Even at a degenerate (synthetic) zero message width, a mailbox that
    // exists carries Slots.ck's fixed 16-byte header — and its slots are the
    // 8-byte arrival stamp.
    let mb = Mailbox::from_terms([("Ping".to_owned(), 4, 0)]);
    assert_eq!(mb.bytes(), 16 + 4 * 8);
}
#[test]
fn each_receive_pays_only_its_own_message_width() {
    // The T9 split, stated as arithmetic: a narrow message does NOT round up
    // to the actor's widest. Under one shared ring both terms would have been
    // sized at 8 + 88.
    let mb = Mailbox::from_terms([("Small".to_owned(), 4, 16), ("Big".to_owned(), 4, 88)]);
    assert_eq!(mb.terms[0].message_size, 8 + 16);
    assert_eq!(mb.terms[1].message_size, 8 + 88);
    assert_eq!(mb.bytes(), (16 + 4 * 24) + (16 + 4 * 96));
}
#[test]
fn the_slot_count_is_the_declared_concurrency_never_a_constant() {
    // T8/D2: each term's depth is what its slot wrote — one source of truth
    // with the generated `ck_mbb_i()`, written from the same number.
    let mb = Mailbox::from_terms([("Inc".to_owned(), 12, 0), ("Report".to_owned(), 4, 0)]);
    assert_eq!(mb.terms[0].concurrency, 12);
    assert_eq!(mb.terms[0].bytes(), 16 + 12 * 8);
    assert_eq!(mb.terms[1].bytes(), 16 + 4 * 8);
    assert_eq!(mb.bytes(), 112 + 48);
}

// ---- FS5.1: capture factor (synthetic — no lambdas in the front-end) -------

#[test]
fn capture_size_empty_is_zero() {
    // SYNTHETIC: no closures exist yet; this exercises the factor's mechanism.
    assert_eq!(capture_size(&[], &FakeLayout::new()).bounded_bytes, 0);
}
#[test]
fn capture_size_of_one_int_is_one_word() {
    // SYNTHETIC.
    assert_eq!(capture_size(&[int()], &FakeLayout::new()).bounded_bytes, 8);
}
#[test]
fn capture_size_sums_captured_vars() {
    // SYNTHETIC: capturing { Int, {Int,Int}, Int } → 8 + 16 + 8.
    let l = FakeLayout::new().record(1, &[("x", int()), ("y", int())]);
    let c = capture_size(&[int(), rec(1), int()], &l);
    assert_eq!(c.bounded_bytes, 8 + 16 + 8);
    assert!(c.is_bounded());
}
#[test]
fn capture_size_string_capture_is_bounded_by_its_written_bound() {
    // SYNTHETIC: capturing a `String<8>` free var — handle AND content counted.
    let c = capture_size(&[int(), string_ty()], &FakeLayout::new());
    assert_eq!(c.bounded_bytes, 8 + 16 + 8);
    assert!(c.is_bounded());
}
#[test]
fn capture_size_unbounded_string_capture_reports_its_path() {
    let c = capture_size(&[int(), unbounded_string_ty()], &FakeLayout::new());
    assert_eq!(c.bounded_bytes, 24);
    assert_eq!(c.unbounded.len(), 1);
    assert_eq!(c.unbounded[0].path, "capture.1", "the second captured var");
    assert_eq!(c.unbounded[0].reason, UnboundedReason::StringContent);
}

// ---- FS5.1: deepest call chain (max path, not sum of all frames) -----------

/// A fully-bounded frame of exactly `n` bytes.
fn frame(n: u64) -> TypeSize {
    TypeSize {
        bounded_bytes: n,
        unbounded: Vec::new(),
    }
}
/// A frame of `n` bounded bytes plus one unbounded component (a `String`).
fn unbounded_frame(n: u64) -> TypeSize {
    TypeSize {
        bounded_bytes: n,
        unbounded: vec![UnboundedComponent {
            path: String::new(),
            ty: "String".to_owned(),
            reason: UnboundedReason::StringContent,
        }],
    }
}

#[test]
fn deepest_chain_single_node_is_its_own_frame() {
    // A 0-callee entry = its own frame footprint, nothing more.
    let mut g = CallGraph::new();
    let e = g.add_node(frame(40), vec![]);
    assert_eq!(deepest_chain(&g, e).bounded_bytes, 40);
}
#[test]
fn deepest_chain_linear_chain_sums() {
    // entry(8) → a(16) → b(4): a live stack holds all three = 28.
    let mut g = CallGraph::new();
    let b = g.add_node(frame(4), vec![]);
    let a = g.add_node(frame(16), vec![b]);
    let e = g.add_node(frame(8), vec![a]);
    assert_eq!(deepest_chain(&g, e).bounded_bytes, 8 + 16 + 4);
}
#[test]
fn deepest_chain_branching_takes_the_heavier_path() {
    // entry → { a(100), b(10) }: the stack must fit the heavier branch = 100.
    let mut g = CallGraph::new();
    let a = g.add_node(frame(100), vec![]);
    let b = g.add_node(frame(10), vec![]);
    let e = g.add_node(frame(0), vec![a, b]);
    assert_eq!(deepest_chain(&g, e).bounded_bytes, 100);
}
#[test]
fn deepest_chain_is_max_path_not_sum_of_all_frames() {
    // THE distinguisher. entry(1) → { a(100) → c(5),  b(10) }.
    //   max path      = entry + a + c        = 1 + 100 + 5 = 106.
    //   sum of frames = entry + a + c + b     = 1 + 100 + 5 + 10 = 116.
    // A stack holds one active chain, so the answer is the MAX PATH (106),
    // never the sum of every frame in the graph (116).
    let mut graph = CallGraph::new();
    let leaf = graph.add_node(frame(5), vec![]);
    let heavy = graph.add_node(frame(100), vec![leaf]);
    let light = graph.add_node(frame(10), vec![]);
    let entry = graph.add_node(frame(1), vec![heavy, light]);
    let chain = deepest_chain(&graph, entry);
    assert_eq!(chain.bounded_bytes, 106, "the heaviest root→leaf path");
    assert_ne!(chain.bounded_bytes, 116, "never the sum of every frame");
}
#[test]
fn deepest_chain_shallow_but_heavy_branch_wins() {
    // entry → { a(5) → c(5) → d(5) [=15 deep],  b(100) [shallow] }.
    // Depth alone would pick the a-chain; footprint picks b (100 > 15).
    let mut graph = CallGraph::new();
    let deep3 = graph.add_node(frame(5), vec![]);
    let deep2 = graph.add_node(frame(5), vec![deep3]);
    let deep1 = graph.add_node(frame(5), vec![deep2]);
    let shallow = graph.add_node(frame(100), vec![]);
    let entry = graph.add_node(frame(0), vec![deep1, shallow]);
    assert_eq!(deepest_chain(&graph, entry).bounded_bytes, 100);
}
#[test]
fn deepest_chain_unbounded_node_on_any_path_propagates() {
    // Even on the *lighter* branch, an unbounded allocation makes the whole
    // reachable graph unbounded (honesty is graph-wide, not path-local).
    let mut g = CallGraph::new();
    let heavy = g.add_node(frame(100), vec![]);
    let light = g.add_node(unbounded_frame(0), vec![]);
    let e = g.add_node(frame(0), vec![heavy, light]);
    let chain = deepest_chain(&g, e);
    assert_eq!(chain.bounded_bytes, 100, "bounded part = heaviest path");
    assert!(!chain.unbounded.is_empty(), "the light branch is unbounded");
    assert!(
        chain
            .unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::StringContent)
    );
}
#[test]
fn deepest_chain_diamond_counts_shared_node_once_in_unbounded() {
    // entry → { a, b } → shared(unbounded). The shared node is reachable twice
    // but its unbounded component is collected once.
    let mut g = CallGraph::new();
    let shared = g.add_node(unbounded_frame(8), vec![]);
    let a = g.add_node(frame(0), vec![shared]);
    let b = g.add_node(frame(0), vec![shared]);
    let e = g.add_node(frame(0), vec![a, b]);
    let chain = deepest_chain(&g, e);
    assert_eq!(
        chain.unbounded.len(),
        1,
        "shared unbounded node counted once"
    );
    assert_eq!(chain.bounded_bytes, 8);
}
#[test]
fn deepest_chain_cycle_is_reported_recursive_not_looped() {
    // A → B → A. FS5.1 assumes a DAG; a cycle is surfaced as Recursive, never
    // an infinite loop (FS5.2 owns `fn rec<N>` depth bounds).
    let mut g = CallGraph::new();
    let a = g.add_node(frame(8), vec![]); // placeholder callees fixed below
    let b = g.add_node(frame(8), vec![a]);
    g.nodes[a].callees = vec![b];
    let chain = deepest_chain(&g, a);
    assert!(
        chain
            .unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::Recursive),
        "the cycle is reported as Recursive"
    );
}
#[test]
fn deepest_chain_out_of_range_entry_is_zero() {
    let g = CallGraph::new();
    assert_eq!(deepest_chain(&g, 0).bounded_bytes, 0);
}

// ---- FS5.1: per-actor region assembly (assemble_arena) ---------------------

#[test]
fn assemble_arena_composes_three_regions() {
    let a = assemble_arena(&frame(16), &frame(40), Mailbox::default());
    assert_eq!(a.state_bytes, 16);
    assert_eq!(a.call_stack.frame_bytes, 40);
    assert_eq!(a.call_stack.recursion_depth, 1);
    assert_eq!(a.bounded_bytes(), 56);
    assert!(a.is_bounded());
}
#[test]
fn assemble_arena_includes_a_synthetic_mailbox() {
    // SYNTHETIC mailbox (no real `send`): one term, Slots.ck's 16-byte header
    // + 4 slots of 8 = 48, folded into the total.
    let a = assemble_arena(
        &frame(16),
        &frame(40),
        Mailbox::from_terms([("Ping".to_owned(), 4, 0)]),
    );
    assert_eq!(a.bounded_bytes(), 16 + 40 + 48);
}
#[test]
fn assemble_arena_prefixes_unbounded_by_region() {
    let a = assemble_arena(
        &unbounded_frame(16),
        &unbounded_frame(40),
        Mailbox::default(),
    );
    assert!(!a.is_bounded());
    assert_eq!(a.unbounded.len(), 2);
    assert!(a.unbounded.iter().any(|c| c.path == "state"));
    assert!(a.unbounded.iter().any(|c| c.path == "stack"));
}
#[test]
fn assemble_arena_all_bounded_is_bounded() {
    let a = assemble_arena(&frame(0), &frame(0), Mailbox::default());
    assert!(a.is_bounded());
    assert_eq!(a.bounded_bytes(), 0);
}

// ---- FS5.2: recursion-aware call-stack sizing (`deepest_chain_rec`) ---------

#[test]
fn rec_non_recursive_graph_matches_plain_deepest_chain() {
    // With no cycles and no declared depths, the recursion-aware pass is
    // identical to the FS5.1 DAG pass (regression guard).
    let mut g = CallGraph::new();
    let e = g.add_node(frame(8), vec![1, 2]);
    g.add_node(frame(16), vec![3]);
    g.add_node(frame(4), vec![]);
    g.add_node(frame(2), vec![]);
    assert_eq!(
        deepest_chain_rec(&g, e).bounded_bytes,
        deepest_chain(&g, e).bounded_bytes
    );
    // Heaviest path is entry(8) → n1(16) → n3(2) = 26.
    assert_eq!(deepest_chain_rec(&g, e).bounded_bytes, 26);
}

#[test]
fn rec_fib_direct_self_recursion_reserves_n_plus_one_frames() {
    // `fn rec<10> fib` with a self-edge → frame × (10 + 1) = 11 frames.
    let mut g = CallGraph::new();
    let fib = g.add_rec_node(frame(8), vec![0], Some(10));
    let chain = deepest_chain_rec(&g, fib);
    assert!(chain.is_bounded(), "a bounded recursion is not unbounded");
    assert_eq!(chain.bounded_bytes, 8 * 11, "11 frames of an 8-byte frame");
}

#[test]
fn rec_fib_reached_from_an_entry_adds_the_entry_frame_once() {
    // entry(8) → fib(8, self, rec<10>): 8 + 8×11 = 96.
    let mut g = CallGraph::new();
    let entry = g.add_node(frame(8), vec![1]);
    g.add_rec_node(frame(8), vec![1], Some(10));
    assert_eq!(deepest_chain_rec(&g, entry).bounded_bytes, 8 + 8 * 11);
}

#[test]
fn rec_unbounded_self_cycle_is_reported_recursive_not_sized() {
    // A self-edge with NO declared depth cannot be sized — reported Recursive
    // (E0901 fires in parallel via `analyze_recursion`).
    let mut g = CallGraph::new();
    let n = g.add_node(frame(8), vec![0]);
    let chain = deepest_chain_rec(&g, n);
    assert!(!chain.is_bounded());
    assert!(
        chain
            .unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::Recursive)
    );
}

#[test]
fn rec_mutual_cycle_reserves_sum_of_frames_times_bound() {
    // a(8) ↔ b(16), rec<5> on a: (8 + 16) × (5 + 1) = 144.
    let mut g = CallGraph::new();
    let a = g.add_rec_node(frame(8), vec![1], Some(5));
    g.add_node(frame(16), vec![0]);
    let chain = deepest_chain_rec(&g, a);
    assert!(chain.is_bounded(), "{chain:?}");
    assert_eq!(chain.bounded_bytes, (8 + 16) * 6);
}

#[test]
fn rec_mutual_cycle_with_different_bounds_takes_the_max() {
    // a(8, rec<3>) ↔ b(16, rec<7>): the SCC reserves (8+16) × (max(3,7)+1) = 192.
    let mut g = CallGraph::new();
    let a = g.add_rec_node(frame(8), vec![1], Some(3));
    g.add_rec_node(frame(16), vec![0], Some(7));
    assert_eq!(deepest_chain_rec(&g, a).bounded_bytes, (8 + 16) * 8);
}

#[test]
fn rec_transitive_cycle_reserves_the_whole_body_times_bound() {
    // a(8) → b(16) → c(4) → a, rec<2> on c: (8+16+4) × 3 = 84.
    let mut g = CallGraph::new();
    let a = g.add_node(frame(8), vec![1]);
    g.add_node(frame(16), vec![2]);
    g.add_rec_node(frame(4), vec![0], Some(2));
    assert_eq!(deepest_chain_rec(&g, a).bounded_bytes, (8 + 16 + 4) * 3);
}

#[test]
fn rec_bounded_cycle_plus_a_non_cycle_tail() {
    // entry(4) → cycle{a(8)↔b(16), rec<1>} and the cycle also calls leaf(100).
    // Bounded = entry(4) + cycle((8+16)×2 = 48) + leaf(100) = 152.
    let mut g = CallGraph::new();
    let entry = g.add_node(frame(4), vec![1]);
    g.add_rec_node(frame(8), vec![2, 3], Some(1)); // a → b, leaf
    g.add_node(frame(16), vec![1]); // b → a
    g.add_node(frame(100), vec![]); // leaf
    assert_eq!(
        deepest_chain_rec(&g, entry).bounded_bytes,
        4 + (8 + 16) * 2 + 100
    );
}

#[test]
fn rec_unbounded_frame_inside_a_bounded_cycle_still_propagates() {
    // A bounded cycle whose member frame is itself unbounded (a bare String):
    // the byte multiple is computed but the actor stays unbounded (honesty).
    let mut g = CallGraph::new();
    let a = g.add_rec_node(unbounded_frame(8), vec![0], Some(3));
    let chain = deepest_chain_rec(&g, a);
    assert!(!chain.is_bounded());
    assert_eq!(chain.bounded_bytes, 8 * 4);
}

#[test]
fn rec_out_of_range_entry_is_zero() {
    let g = CallGraph::new();
    assert_eq!(deepest_chain_rec(&g, 0).bounded_bytes, 0);
}

// ---- stack-2b: the call-DEPTH fold (`deepest_chain_depth` / `trail_depth`) --
//
// The same Tarjan/condensation/longest-path core as the byte fold above,
// weighing every function 1 instead of its frame bytes. Every test below is
// deliberately paired with a byte assertion where the two must agree in SHAPE
// but not in unit, and `byte_fold_is_unchanged_by_the_counting_refactor` pins
// that parameterizing the core moved no byte.

/// A frame carrying the ONE reason that defeats a depth fold: a call edge the
/// graph could not see.
fn unpriced_indirect_frame(n: u64) -> TypeSize {
    TypeSize {
        bounded_bytes: n,
        unbounded: vec![UnboundedComponent {
            path: String::new(),
            ty: "<indirect call>".to_owned(),
            reason: UnboundedReason::IndirectTargetUnknown,
        }],
    }
}

#[test]
fn depth_of_a_linear_chain_is_its_length() {
    // a → b → c → d: four activations live at the leaf, whatever they weigh.
    let mut g = CallGraph::new();
    let a = g.add_node(frame(8), vec![1]);
    g.add_node(frame(16), vec![2]);
    g.add_node(frame(4), vec![3]);
    g.add_node(frame(100), vec![]);
    let depth = deepest_chain_depth(&g, a);
    assert!(depth.is_bounded(), "{depth:?}");
    assert_eq!(depth.bounded_bytes, 4, "four frames");
    // The byte fold over the same graph is the byte sum — a different number
    // for a different question, off one walk.
    assert_eq!(deepest_chain_rec(&g, a).bounded_bytes, 8 + 16 + 4 + 100);
}

#[test]
fn depth_of_a_diamond_takes_the_longest_path_not_the_node_count() {
    // a → {b → d, c}, and d. Six nodes exist on no single chain: the deepest
    // path a→b→d is 3 frames, and the heaviest branch by BYTES is the other one.
    let mut g = CallGraph::new();
    let a = g.add_node(frame(1), vec![1, 2]);
    g.add_node(frame(1), vec![3]); // b → d
    g.add_node(frame(1000), vec![]); // c, heavy but shallow
    g.add_node(frame(1), vec![]); // d
    assert_eq!(deepest_chain_depth(&g, a).bounded_bytes, 3);
    // The byte fold disagrees about WHICH path is deepest, and must: the
    // heaviest chain is a→c. Two questions, two answers, one graph.
    assert_eq!(deepest_chain_rec(&g, a).bounded_bytes, 1 + 1000);
}

#[test]
fn depth_of_a_rec_cycle_is_the_scc_size_times_n_plus_one() {
    // entry → {a(rec<3>) ↔ b}: the cycle stacks |SCC| × (N+1) = 2 × 4 = 8
    // activations, and the entry adds its own one.
    let mut g = CallGraph::new();
    let entry = g.add_node(frame(4), vec![1]);
    g.add_rec_node(frame(8), vec![2], Some(3));
    g.add_node(frame(16), vec![1]);
    let depth = deepest_chain_depth(&g, entry);
    assert!(depth.is_bounded(), "{depth:?}");
    assert_eq!(depth.bounded_bytes, 1 + 2 * 4);
    // The byte fold prices the SAME cycle at Σ(frames) × (N+1).
    assert_eq!(deepest_chain_rec(&g, entry).bounded_bytes, 4 + (8 + 16) * 4);
}

#[test]
fn depth_of_an_undeclared_cycle_is_unbounded() {
    // No `rec<N>` anywhere in the cycle: the count cannot be discharged, and
    // the fold reports it rather than fabricating a multiplier.
    let mut g = CallGraph::new();
    let a = g.add_node(frame(8), vec![1]);
    g.add_node(frame(8), vec![0]);
    let depth = deepest_chain_depth(&g, a);
    assert!(!depth.is_bounded());
    assert!(
        depth
            .unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::Recursive)
    );
}

#[test]
fn a_byte_only_unbounded_reason_does_not_unbound_the_frame_count() {
    // A bare `String` in a frame makes the REGION unsizable and leaves the
    // DEPTH a complete number: an unbounded width is not an extra activation.
    let mut g = CallGraph::new();
    let a = g.add_node(unbounded_frame(8), vec![1]);
    g.add_node(frame(8), vec![]);
    assert!(!deepest_chain_rec(&g, a).is_bounded());
    let depth = deepest_chain_depth(&g, a);
    assert!(depth.is_bounded(), "{depth:?}");
    assert_eq!(depth.bounded_bytes, 2);
}

#[test]
fn an_unpriced_indirect_edge_unbounds_the_frame_count() {
    // The fail-closed direction of ruling #46 (2): an edge nobody enumerated
    // defeats the count itself, so the capacity is refused, not guessed.
    let mut g = CallGraph::new();
    let a = g.add_node(frame(8), vec![1]);
    g.add_node(unpriced_indirect_frame(8), vec![]);
    let depth = deepest_chain_depth(&g, a);
    assert!(!depth.is_bounded());
    assert!(
        depth
            .unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::IndirectTargetUnknown)
    );
}

#[test]
fn trail_depth_takes_the_deepest_root_and_ignores_what_no_root_reaches() {
    // Two roots over one graph: r0 → a → b (3 frames), r1 → a (2). The trail
    // holds the deepest chain either root can run. Node 4 is a 40-deep
    // unreachable chain and an unpriced indirect site — it never executes, so
    // it must neither lengthen nor unbound the capacity.
    let mut g = CallGraph::new();
    let r0 = g.add_node(frame(1), vec![2]);
    let r1 = g.add_node(frame(1), vec![2]);
    g.add_node(frame(1), vec![3]); // a → b
    g.add_node(frame(1), vec![]); // b
    g.add_node(unpriced_indirect_frame(1), vec![]); // unreachable
    let trail = g.add_node(frame(1), vec![]);
    let depth = trail_depth(&g, &[r0, r1]);
    assert!(depth.is_bounded(), "{depth:?}");
    assert_eq!(depth.bounded_bytes, 3);
    // A root set that reaches nothing else is that root's own single frame,
    // and an empty / out-of-range root set is the honest zero.
    assert_eq!(trail_depth(&g, &[trail]).bounded_bytes, 1);
    assert_eq!(trail_depth(&g, &[]).bounded_bytes, 0);
    assert_eq!(trail_depth(&g, &[99]).bounded_bytes, 0);
}

#[test]
fn byte_fold_is_unchanged_by_the_counting_refactor() {
    // The regression guard the stack-2b refactor owes the byte fold: over the
    // four graph shapes the depth tests use, `deepest_chain_rec` returns the
    // pre-refactor numbers, computed here from the byte law by hand.
    let mut linear = CallGraph::new();
    let l = linear.add_node(frame(8), vec![1]);
    linear.add_node(frame(16), vec![2]);
    linear.add_node(frame(4), vec![]);
    assert_eq!(deepest_chain_rec(&linear, l).bounded_bytes, 28);

    let mut diamond = CallGraph::new();
    let d = diamond.add_node(frame(2), vec![1, 2]);
    diamond.add_node(frame(3), vec![]);
    diamond.add_node(frame(5), vec![]);
    assert_eq!(deepest_chain_rec(&diamond, d).bounded_bytes, 7);

    let mut cycle = CallGraph::new();
    let c = cycle.add_rec_node(frame(8), vec![1], Some(2));
    cycle.add_node(frame(16), vec![0]);
    assert_eq!(deepest_chain_rec(&cycle, c).bounded_bytes, (8 + 16) * 3);

    let mut open = CallGraph::new();
    let o = open.add_node(frame(8), vec![0]);
    let chain = deepest_chain_rec(&open, o);
    assert_eq!(chain.bounded_bytes, 0);
    assert!(
        chain
            .unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::Recursive)
    );
}
