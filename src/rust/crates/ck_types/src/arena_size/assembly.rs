//! FS5.1 — per-actor arena **assembly**: the capture factor, the pure
//! deepest-call-chain math, and the region composer. Split out of
//! [`super`] (the FS5.0 composition core) to keep each file under the R3
//! line-count cap while staying one cohesive `arena_size` surface (re-exported
//! from `super`).
//!
//! These build *on top of* FS5.0's [`TypeSize`] / [`ArenaSize`] without reshaping
//! it: [`capture_size`] mirrors `super::frame_size`; [`deepest_chain`] turns a
//! pure [`CallGraph`] into the call-stack region size; [`assemble_arena`] folds
//! pre-computed region footprints into an [`ArenaSize`] per the locked model
//! `state region + (concurrent_entries × call stack) + mailbox`
//! (`docs/impl/memory-model/arenas.md`).

use crate::Ty;

use super::{
    ArenaSize, CallStack, Mailbox, TypeLayout, TypeSize, UnboundedComponent, UnboundedReason,
    component, prefix_paths, type_size,
};

/// Compute a lambda / closure's **free-variable capture footprint**: Σ of the
/// captured free vars' [`type_size`]s (each captured var needs reserved space in
/// the closure's frame — `docs/impl/memory-model/arenas.md`, "closure capture").
///
/// **Synthetic plumbing (FS5.1).** The current front-end has **no lambdas /
/// closures**, so no real program produces captures — this is the *factor's*
/// mechanism, exercised only by clearly-labelled synthetic inputs (a hand-built
/// `&[Ty]`). It is intentionally identical in shape to [`frame_size`] (a frame's
/// locals and a closure's captures are both "reserved slots, Σ of their sizes");
/// when lambdas land, the body-allocation analysis folds this into the capturing
/// frame's footprint. Not wired from real programs today — documented gap.
#[must_use]
pub fn capture_size(captured: &[Ty], layout: &impl TypeLayout) -> TypeSize {
    let mut out = TypeSize::default();
    for (i, ty) in captured.iter().enumerate() {
        let mut sub = type_size(ty, layout);
        prefix_paths(&mut sub.unbounded, &format!("capture.{i}"));
        out.combine(sub);
    }
    out
}

/// One node of a [`CallGraph`]: a function's own frame footprint plus the indices
/// of the functions it directly calls. The frame footprint is the caller-supplied
/// per-frame size (in the real pipeline, `ck_lower`'s body-allocation analysis
/// over that fn's Floor IR body); the edges are its direct callees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallNode {
    /// This function's own frame footprint (Σ of its arena allocations).
    pub frame: TypeSize,
    /// The indices (into [`CallGraph::nodes`]) of this function's direct callees.
    pub callees: Vec<usize>,
}

/// A reachable call graph, as an index-keyed node list. The driver builds one
/// from an actor entry's transitive user-fn callees (`ck_driver::user_fns`), then
/// asks [`deepest_chain`] for the call-stack region size. Kept a **pure**,
/// Floor-IR-free structure so the correctness-critical deepest-path math is
/// exactly unit-testable with hand-built frame sizes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallGraph {
    /// The graph's nodes; edges reference these by index.
    pub nodes: Vec<CallNode>,
}

impl CallGraph {
    /// An empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a node with frame footprint `frame` and direct callee indices
    /// `callees`, returning its index. Callees may be added later (forward
    /// references are fine — indices are resolved only during traversal).
    pub fn add_node(&mut self, frame: TypeSize, callees: Vec<usize>) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(CallNode { frame, callees });
        idx
    }
}

/// The **call-stack region** size for an actor whose entry is node `entry`:
/// the **deepest** reachable call chain's summed frame footprint (a live stack
/// holds the whole active chain, so the stack must fit the *longest* path — not
/// the sum of every frame in the graph, and not any single frame).
///
/// - **Bounded part** = the max over all root→leaf paths of the Σ of each
///   frame's `bounded_bytes`. A branching graph takes the heaviest path, not the
///   sum of both branches (the distinguishing property — see the tests).
/// - **Unbounded part** = **every** unbounded component reachable from `entry`
///   (each visited once), because *any* unbounded allocation anywhere in the
///   reachable graph makes the actor unbounded — honesty is graph-wide, while the
///   bounded stack size is path-local.
/// - **Recursion (out of FS5.1 scope).** The reachable graph is assumed a DAG.
///   If a cycle is detected the chain is not computable here; it is surfaced as
///   an [`UnboundedReason::Recursive`] component (FS5.2 owns `fn rec<N>` depth
///   bounds) rather than looping forever.
#[must_use]
pub fn deepest_chain(graph: &CallGraph, entry: usize) -> TypeSize {
    if entry >= graph.nodes.len() {
        return TypeSize::default();
    }
    let mut collected: Vec<UnboundedComponent> = Vec::new();
    let mut seen_unbounded: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut depth_memo: std::collections::HashMap<usize, u64> = std::collections::HashMap::new();
    let mut on_path: Vec<usize> = Vec::new();
    let bounded = deepest_bounded(
        graph,
        entry,
        &mut on_path,
        &mut depth_memo,
        &mut collected,
        &mut seen_unbounded,
    );
    TypeSize {
        bounded_bytes: bounded,
        unbounded: collected,
    }
}

/// The max root→leaf Σ of `bounded_bytes` from `node`, collecting every reachable
/// node's unbounded components once (into `collected`, guarded by `seen`). `memo`
/// caches a node's deepest bounded sub-depth (DAG-safe); `on_path` detects a
/// cycle, which is surfaced as a [`UnboundedReason::Recursive`] component and cut.
fn deepest_bounded(
    graph: &CallGraph,
    node: usize,
    on_path: &mut Vec<usize>,
    memo: &mut std::collections::HashMap<usize, u64>,
    collected: &mut Vec<UnboundedComponent>,
    seen: &mut std::collections::HashSet<usize>,
) -> u64 {
    if on_path.contains(&node) {
        // A cycle: not computable in FS5.1 (DAG assumed). Surface, do not loop.
        collected.push(component(
            &format!("call.{node}"),
            "<call cycle>",
            UnboundedReason::Recursive,
        ));
        return 0;
    }
    let frame = &graph.nodes[node].frame;
    if seen.insert(node) {
        let mut own = frame.unbounded.clone();
        prefix_paths(&mut own, &format!("call.{node}"));
        collected.extend(own);
    }
    if let Some(&cached) = memo.get(&node) {
        return cached;
    }
    on_path.push(node);
    let mut best_child = 0u64;
    for &callee in &graph.nodes[node].callees {
        let child = deepest_bounded(graph, callee, on_path, memo, collected, seen);
        best_child = best_child.max(child);
    }
    on_path.pop();
    let total = frame.bounded_bytes.saturating_add(best_child);
    memo.insert(node, total);
    total
}

/// Assemble a per-actor [`ArenaSize`] from **pre-computed region footprints** —
/// the model `state region + (concurrent_entries × call stack) + mailbox`
/// (`docs/impl/memory-model/arenas.md`), with `concurrent_entries` and
/// `recursion_depth` at `1` (FS5.1 scope). This is the region-composer the driver
/// query uses once it has the state footprint (Σ of the actor's state fields) and
/// the call-stack footprint ([`deepest_chain`]); `arena_size` is the sibling that
/// takes a raw supplied `state_fields` + `call_chain` instead.
///
/// Region-tagged unbounded paths (`state.…`, `stack.…`) let a report point at
/// *which* region is unbounded. The mailbox is a named factor (`0` today — no
/// `send` in the front-end).
#[must_use]
pub fn assemble_arena(state: &TypeSize, stack: &TypeSize, mailbox: Mailbox) -> ArenaSize {
    let mut unbounded = Vec::new();
    let mut s = state.unbounded.clone();
    prefix_paths(&mut s, "state");
    unbounded.extend(s);
    let mut st = stack.unbounded.clone();
    prefix_paths(&mut st, "stack");
    unbounded.extend(st);
    ArenaSize {
        state_bytes: state.bounded_bytes,
        call_stack: CallStack {
            frame_bytes: stack.bounded_bytes,
            recursion_depth: 1,
        },
        mailbox,
        unbounded,
    }
}
