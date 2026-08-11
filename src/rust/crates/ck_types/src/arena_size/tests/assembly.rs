//! FS5.1 assembly tests: the synthetic mailbox / capture factors, the pure
//! deepest-call-chain math (incl. the max-path-vs-sum distinguisher), and the
//! per-actor region composer. Split out of [`super`] to stay under the R3
//! line-count cap; the shared fixtures (`FakeLayout`, `int`, `rec`) live in
//! `super`.

use super::{FakeLayout, int, rec, string_ty};
use crate::arena_size::{
    CallGraph, Mailbox, TypeSize, UnboundedComponent, UnboundedReason, assemble_arena,
    capture_size, deepest_chain, deepest_chain_rec,
};

// ---- T6: the mailbox factor, wired from the §2a desugar's real ring shape --

#[test]
fn mailbox_zero_capacity_is_zero() {
    // A ring with no blocks never exists (the desugar's honest zero for a
    // receive-less actor) — no header either.
    let mb = Mailbox {
        max_messages: 0,
        message_size: 64,
    };
    assert_eq!(mb.bytes(), 0);
}
#[test]
fn mailbox_capacity_present_adds_ring_header() {
    // A ring with a real capacity always carries Ring.ck's fixed 40-byte,
    // 5-word header, even at a degenerate (synthetic) zero block width.
    let mb = Mailbox {
        max_messages: 32,
        message_size: 0,
    };
    assert_eq!(mb.bytes(), 40);
}
#[test]
fn mailbox_capacity_times_size_plus_header() {
    // 16 blocks of 24 bytes each, plus the 40-byte ring header = 424.
    let mb = Mailbox {
        max_messages: 16,
        message_size: 24,
    };
    assert_eq!(mb.bytes(), 424);
}

// ---- T6/T8: `Mailbox::from_ring` — the desugar's `ck_blk`/`ck_ringbytes`
// numbers, from the driver's resolved per-receive message widths and the
// declared `concurrency N` the emitted text was sized from ------------------

#[test]
fn from_ring_no_receives_is_the_honest_zero() {
    // A receive-less actor's page emits no `ck_blk`/`ck_ringbytes` at all
    // today (`plan_actor_state.md` §2a) — no widths, no ring.
    let mb = Mailbox::from_ring(0, &[]);
    assert_eq!(mb, Mailbox::default());
    assert_eq!(mb.bytes(), 0);
}
#[test]
fn from_ring_counter_shape() {
    // `counter`'s Counter actor: two zero-field messages (`Inc {}`,
    // `Report {}`), neither slot writing a `concurrency` clause — 4 + 4
    // blocks of `ck_blk = 8 + max(0, 0) = 8`, ring `40 + 8 * 8 = 104`.
    let mb = Mailbox::from_ring(8, &[0, 0]);
    assert_eq!(mb.max_messages, 8);
    assert_eq!(mb.message_size, 8);
    assert_eq!(mb.bytes(), 104);
}
#[test]
fn from_ring_takes_the_max_across_receives() {
    // Two receive slots of different message widths: the block is sized for
    // the WIDER one — the ring is one shared shape across the receive set.
    let mb = Mailbox::from_ring(8, &[16, 88]);
    assert_eq!(mb.message_size, 8 + 88);
    assert_eq!(mb.bytes(), 40 + 8 * (8 + 88));
}
#[test]
fn from_ring_capacity_is_the_declared_concurrency_never_a_constant() {
    // T8: the block count is the Σ of the receive slots' declared
    // `concurrency N` — one source of truth with the generated
    // `ck_ringbytes()`, which is written with the same number.
    let mb = Mailbox::from_ring(12 + 4, &[0, 0]);
    assert_eq!(mb.max_messages, 16);
    assert_eq!(mb.bytes(), 40 + 16 * 8);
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
fn capture_size_string_capture_is_unbounded_with_path() {
    // SYNTHETIC: capturing a `String` free var — handle counted, content unbounded.
    let c = capture_size(&[int(), string_ty()], &FakeLayout::new());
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
    let a = assemble_arena(
        &frame(16),
        &frame(40),
        Mailbox {
            max_messages: 0,
            message_size: 0,
        },
    );
    assert_eq!(a.state_bytes, 16);
    assert_eq!(a.call_stack.frame_bytes, 40);
    assert_eq!(a.call_stack.recursion_depth, 1);
    assert_eq!(a.bounded_bytes(), 56);
    assert!(a.is_bounded());
}
#[test]
fn assemble_arena_includes_a_synthetic_mailbox() {
    // SYNTHETIC mailbox (no real `send`): 40-byte header + 4 × 8 = 72 folded
    // into the total.
    let a = assemble_arena(
        &frame(16),
        &frame(40),
        Mailbox {
            max_messages: 4,
            message_size: 8,
        },
    );
    assert_eq!(a.bounded_bytes(), 16 + 40 + 72);
}
#[test]
fn assemble_arena_prefixes_unbounded_by_region() {
    let a = assemble_arena(
        &unbounded_frame(16),
        &unbounded_frame(40),
        Mailbox {
            max_messages: 0,
            message_size: 0,
        },
    );
    assert!(!a.is_bounded());
    assert_eq!(a.unbounded.len(), 2);
    assert!(a.unbounded.iter().any(|c| c.path == "state"));
    assert!(a.unbounded.iter().any(|c| c.path == "stack"));
}
#[test]
fn assemble_arena_all_bounded_is_bounded() {
    let a = assemble_arena(
        &frame(0),
        &frame(0),
        Mailbox {
            max_messages: 0,
            message_size: 0,
        },
    );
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
