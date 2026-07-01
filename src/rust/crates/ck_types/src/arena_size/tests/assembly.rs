//! FS5.1 assembly tests: the synthetic mailbox / capture factors, the pure
//! deepest-call-chain math (incl. the max-path-vs-sum distinguisher), and the
//! per-actor region composer. Split out of [`super`] to stay under the R3
//! line-count cap; the shared fixtures (`FakeLayout`, `int`, `rec`) live in
//! `super`.

use super::{FakeLayout, int, rec};
use crate::Ty;
use crate::arena_size::{
    CallGraph, Mailbox, TypeSize, UnboundedComponent, UnboundedReason, assemble_arena,
    capture_size, deepest_chain,
};

// ---- FS5.1: mailbox factor (synthetic — no `send` in the front-end) --------

#[test]
fn mailbox_zero_capacity_is_zero() {
    // SYNTHETIC: not wired from a real program (no `Mailbox<Msg, N>` yet).
    let mb = Mailbox {
        max_messages: 0,
        message_size: 64,
    };
    assert_eq!(mb.bytes(), 0);
}
#[test]
fn mailbox_zero_message_size_is_zero() {
    // SYNTHETIC.
    let mb = Mailbox {
        max_messages: 32,
        message_size: 0,
    };
    assert_eq!(mb.bytes(), 0);
}
#[test]
fn mailbox_capacity_times_size() {
    // SYNTHETIC: 16 messages of 24 bytes each = 384.
    let mb = Mailbox {
        max_messages: 16,
        message_size: 24,
    };
    assert_eq!(mb.bytes(), 384);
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
    let c = capture_size(&[int(), Ty::String], &FakeLayout::new());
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
    // SYNTHETIC mailbox (no real `send`): 4 × 8 = 32 folded into the total.
    let a = assemble_arena(
        &frame(16),
        &frame(40),
        Mailbox {
            max_messages: 4,
            message_size: 8,
        },
    );
    assert_eq!(a.bounded_bytes(), 16 + 40 + 32);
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
