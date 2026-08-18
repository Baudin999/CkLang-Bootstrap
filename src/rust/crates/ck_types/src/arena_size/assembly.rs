//! FS5.1 — per-actor arena **assembly**: the capture factor, the pure
//! deepest-call-chain math, and the region composer. Split out of
//! [`super`] (the FS5.0 composition core) to keep each file under the R3
//! line-count cap while staying one cohesive `arena_size` surface (re-exported
//! from `super`).
//!
//! These build *on top of* FS5.0's [`TypeSize`] / [`ArenaSize`] without reshaping
//! it: [`capture_size`] mirrors `super::frame_layout`; [`deepest_chain`] turns a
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
/// `&[Ty]`). It is intentionally identical in shape to [`super::frame_layout`] (a frame's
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
    /// The declared `rec<N>` recursion-depth bound, if any (FS5.2). Feeds the
    /// recursion-aware sizing [`deepest_chain_rec`]: a recursive strongly-
    /// connected component reserves `max(N in the SCC) + 1` copies of its frames
    /// (the initial call + `N` re-entries). `None` on a non-recursive node.
    pub recursion_depth: Option<u64>,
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
        self.add_rec_node(frame, callees, None)
    }

    /// Add a node carrying a declared `rec<N>` recursion-depth bound (FS5.2).
    /// `add_node` is the `recursion_depth = None` (non-recursive) case.
    pub fn add_rec_node(
        &mut self,
        frame: TypeSize,
        callees: Vec<usize>,
        recursion_depth: Option<u64>,
    ) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(CallNode {
            frame,
            callees,
            recursion_depth,
        });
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

/// The **recursion-aware call-stack region** size (FS5.2): like [`deepest_chain`]
/// but a *bounded* recursive cycle contributes real bytes instead of being
/// reported unbounded. The rule (`docs/impl/memory-model/arenas.md`, "Three
/// nested bounded regions") has three cases:
///
/// - Direct self-recursion (`fn rec<N> fib`) reserves `frame × (N+1)` — the
///   initial call plus `N` re-entries.
/// - A mutual / transitive cycle (a strongly-connected component of more than one
///   function) reserves the sum of its members' frame bytes, times its maximum
///   declared `N` plus one: the cycle body repeated `N+1` times. When members
///   declare different `N`s the **maximum** is taken — a conservative
///   over-approximation (the deepest any single traversal can reach), so an
///   under-count can never slip through.
/// - A cycle with no declared bound is still surfaced as
///   [`UnboundedReason::Recursive`] (the safety check `analyze_recursion` rejects
///   it as E0901 in parallel; here it simply cannot be sized).
///
/// The graph is condensed to its SCCs (a DAG); the bounded result is the longest
/// SCC-to-leaf path over that condensation (each SCC weighted by the rule above),
/// and the unbounded components are collected graph-wide (any unbounded frame or
/// unbounded cycle anywhere makes the actor unbounded — honesty is graph-wide,
/// the bounded stack size is path-local, exactly as in [`deepest_chain`]).
#[must_use]
pub fn deepest_chain_rec(graph: &CallGraph, entry: usize) -> TypeSize {
    chain_over(graph, &[entry], Metric::Bytes)
}

/// The **call DEPTH**, in FRAMES, of the deepest chain reachable from `entry` —
/// the same walk [`deepest_chain_rec`] makes, weighing every function `1`
/// instead of its frame bytes (a recursive SCC therefore weighs
/// `|SCC| × (max declared N + 1)`, the activation records the cycle can stack).
///
/// This is the number the crash trail's `Ring` capacity is (ruling #46 (2)):
/// the stack's size and the trace's capacity are one walk over one graph,
/// asked for two quantities. The result is a [`TypeSize`] so the two folds
/// share the unbounded plumbing — `bounded_bytes` here counts **frames**, and
/// a caller that treats it as bytes is reading the wrong fold.
///
/// The unbounded set is deliberately NOT the byte fold's: see
/// [`UnboundedReason::affects_depth`]. A `String` of unknown length does not
/// make the chain one activation longer; a call edge nobody enumerated does.
#[must_use]
pub fn deepest_chain_depth(graph: &CallGraph, entry: usize) -> TypeSize {
    chain_over(graph, &[entry], Metric::Frames)
}

/// The crash trail's capacity for one compiled unit: the maximum call depth in
/// FRAMES over the subgraph reachable from **any** of `roots`.
///
/// Per-unit, and that is the point. A unit's trail can only ever hold the
/// frames of a chain that unit actually runs, so folding over the whole graph
/// would let a function no root reaches lengthen — and, if its edges are
/// invisible, unbound — a capacity it can never occupy. Roots out of range are
/// ignored; an empty (or wholly out-of-range) root set is `0` frames, which is
/// the honest answer for a unit with no entry rather than a fabricated one.
#[must_use]
pub fn trail_depth(graph: &CallGraph, roots: &[usize]) -> TypeSize {
    chain_over(graph, roots, Metric::Frames)
}

/// Which quantity a chain fold measures. The SCC partition, the condensation,
/// the longest-path walk and the reachable-unbounded collection are ONE
/// implementation shared by both: the two differ in exactly two places — a
/// node's weight, and which of its unbounded components the fold is entitled to
/// report — and nowhere else, so the frame answer cannot drift from the byte
/// answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Metric {
    /// Bytes — a node weighs its frame's `bounded_bytes` (the call-stack
    /// region's size).
    Bytes,
    /// Frames — a node weighs **1** (the call depth, counted in activation
    /// records).
    Frames,
}

impl Metric {
    /// One node's contribution: its weight, and the unbounded components this
    /// metric reports for it (path-prefixed by the node, as both folds do).
    fn node_weight(self, node: &CallNode, idx: usize) -> (u64, Vec<UnboundedComponent>) {
        let mut own: Vec<UnboundedComponent> = node
            .frame
            .unbounded
            .iter()
            .filter(|c| self == Self::Bytes || c.reason.affects_depth())
            .cloned()
            .collect();
        prefix_paths(&mut own, &format!("call.{idx}"));
        let weight = match self {
            Self::Bytes => node.frame.bounded_bytes,
            Self::Frames => 1,
        };
        (weight, own)
    }
}

/// The graph condensed to its SCC DAG under one [`Metric`]: each node's SCC,
/// the condensation's edges, and each SCC's weight. Built once per fold so a
/// walk over several roots shares one structure (and one memo).
struct Condensation {
    scc_of: Vec<usize>,
    edges: Vec<Vec<usize>>,
    weights: Vec<SccWeight>,
}

/// Partition, weigh and condense `graph` under `metric`.
fn condense(graph: &CallGraph, metric: Metric) -> Condensation {
    let (scc_of, sccs) = scc_partition(graph);
    let weights: Vec<SccWeight> = sccs
        .iter()
        .map(|members| scc_weight(graph, members, metric))
        .collect();
    let edges = condensation_edges(graph, &scc_of, sccs.len());
    Condensation {
        scc_of,
        edges,
        weights,
    }
}

/// The one chain fold both public entry points are instantiations of: the
/// longest weighted path over the condensation DAG from any of `roots`, plus
/// every unbounded component reachable from any of them (each collected once —
/// honesty is graph-wide, the weight is path-local).
fn chain_over(graph: &CallGraph, roots: &[usize], metric: Metric) -> TypeSize {
    let live: Vec<usize> = roots
        .iter()
        .copied()
        .filter(|&r| r < graph.nodes.len())
        .collect();
    if live.is_empty() {
        return TypeSize::default();
    }
    let c = condense(graph, metric);
    let mut memo: Vec<Option<u64>> = vec![None; c.weights.len()];
    let mut seen = vec![false; c.weights.len()];
    let mut bounded = 0u64;
    let mut collected: Vec<UnboundedComponent> = Vec::new();
    for root in live {
        let scc = c.scc_of[root];
        bounded = bounded.max(longest_scc_path(scc, &c.edges, &c.weights, &mut memo));
        collect_reachable_unbounded(scc, &c.edges, &c.weights, &mut seen, &mut collected);
    }
    TypeSize {
        bounded_bytes: bounded,
        unbounded: collected,
    }
}

/// One SCC's contribution: its bounded weight (Σ of its members' weights ×
/// the recursion multiplier where recursive) and its own unbounded components
/// (member-frame unbounded + a `Recursive` marker for an unbounded cycle).
struct SccWeight {
    bounded: u64,
    unbounded: Vec<UnboundedComponent>,
}

/// Compute an SCC's [`SccWeight`] per the FS5.2 rule, under `metric`.
fn scc_weight(graph: &CallGraph, members: &[usize], metric: Metric) -> SccWeight {
    let mut frames_sum = 0u64;
    let mut unbounded: Vec<UnboundedComponent> = Vec::new();
    for &m in members {
        let (weight, own) = metric.node_weight(&graph.nodes[m], m);
        frames_sum = frames_sum.saturating_add(weight);
        unbounded.extend(own);
    }

    let recursive = members.len() > 1 || graph.nodes[members[0]].callees.contains(&members[0]);
    if !recursive {
        return SccWeight {
            bounded: frames_sum,
            unbounded,
        };
    }

    // A recursive SCC: multiply by (max declared N + 1) if a bound is declared.
    let max_depth = members
        .iter()
        .filter_map(|&m| graph.nodes[m].recursion_depth)
        .max();
    let Some(n) = max_depth else {
        // Unbounded cycle: not sizable (E0901 fires in parallel). Report it, do
        // not fabricate a multiplier.
        let repr = members.iter().min().copied().unwrap_or(0);
        unbounded.push(component(
            &format!("call.{repr}"),
            "<call cycle>",
            UnboundedReason::Recursive,
        ));
        return SccWeight {
            bounded: 0,
            unbounded,
        };
    };
    let multiplier = n.saturating_add(1);
    SccWeight {
        bounded: frames_sum.saturating_mul(multiplier),
        unbounded,
    }
}

/// Distinct successor SCCs of each SCC (the condensation DAG's edges), excluding
/// self-edges (an intra-SCC edge is part of the cycle, already priced in).
fn condensation_edges(graph: &CallGraph, scc_of: &[usize], num_sccs: usize) -> Vec<Vec<usize>> {
    let mut edges: Vec<std::collections::BTreeSet<usize>> =
        vec![std::collections::BTreeSet::new(); num_sccs];
    for (v, node) in graph.nodes.iter().enumerate() {
        let sv = scc_of[v];
        for &w in &node.callees {
            let sw = scc_of[w];
            if sv != sw {
                edges[sv].insert(sw);
            }
        }
    }
    edges.into_iter().map(|s| s.into_iter().collect()).collect()
}

/// The longest bounded path over the condensation DAG from `scc`: this SCC's
/// weight plus the heaviest successor path. Memoized (the condensation is a DAG,
/// so no cycle-guard is needed).
fn longest_scc_path(
    scc: usize,
    edges: &[Vec<usize>],
    weights: &[SccWeight],
    memo: &mut [Option<u64>],
) -> u64 {
    if let Some(v) = memo[scc] {
        return v;
    }
    let mut best_child = 0u64;
    for &child in &edges[scc] {
        best_child = best_child.max(longest_scc_path(child, edges, weights, memo));
    }
    let total = weights[scc].bounded.saturating_add(best_child);
    memo[scc] = Some(total);
    total
}

/// Collect every reachable SCC's unbounded components once (graph-wide honesty).
fn collect_reachable_unbounded(
    scc: usize,
    edges: &[Vec<usize>],
    weights: &[SccWeight],
    seen: &mut [bool],
    out: &mut Vec<UnboundedComponent>,
) {
    if seen[scc] {
        return;
    }
    seen[scc] = true;
    out.extend(weights[scc].unbounded.iter().cloned());
    for &child in &edges[scc] {
        collect_reachable_unbounded(child, edges, weights, seen, out);
    }
}

/// Partition the graph into strongly-connected components (Tarjan, iterative).
/// Returns `(scc_of, sccs)`: `scc_of[node]` is the node's SCC index, and
/// `sccs[i]` lists that SCC's member nodes.
fn scc_partition(graph: &CallGraph) -> (Vec<usize>, Vec<Vec<usize>>) {
    let n = graph.nodes.len();
    let mut index_of: Vec<Option<u32>> = vec![None; n];
    let mut lowlink: Vec<u32> = vec![0; n];
    let mut on_stack: Vec<bool> = vec![false; n];
    let mut scc_stack: Vec<usize> = Vec::new();
    let mut scc_of: Vec<usize> = vec![usize::MAX; n];
    let mut sccs: Vec<Vec<usize>> = Vec::new();
    let mut next_index: u32 = 0;
    let mut work: Vec<(usize, usize)> = Vec::new();

    for start in 0..n {
        if index_of[start].is_some() {
            continue;
        }
        work.push((start, 0));
        while let Some(&(v, ci)) = work.last() {
            if ci == 0 {
                index_of[v] = Some(next_index);
                lowlink[v] = next_index;
                next_index += 1;
                scc_stack.push(v);
                on_stack[v] = true;
            }
            let callees = &graph.nodes[v].callees;
            if ci < callees.len() {
                work.last_mut().expect("frame present").1 = ci + 1;
                let w = callees[ci];
                match index_of[w] {
                    None => work.push((w, 0)),
                    Some(idx) => {
                        if on_stack[w] {
                            lowlink[v] = lowlink[v].min(idx);
                        }
                    }
                }
            } else {
                if lowlink[v] == index_of[v].expect("v is indexed") {
                    let id = sccs.len();
                    let mut component = Vec::new();
                    loop {
                        let w = scc_stack.pop().expect("scc stack non-empty");
                        on_stack[w] = false;
                        scc_of[w] = id;
                        component.push(w);
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(component);
                }
                work.pop();
                if let Some(&(parent, _)) = work.last() {
                    lowlink[parent] = lowlink[parent].min(lowlink[v]);
                }
            }
        }
    }
    (scc_of, sccs)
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
