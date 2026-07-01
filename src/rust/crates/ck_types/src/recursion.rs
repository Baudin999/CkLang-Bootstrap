//! FS5.2 — the **recursion-cycle safety check** (pure call-graph analysis).
//!
//! The recursion-bounds principle (locked 2026-05-28) requires: **no infinite
//! recursion**. Every function that participates in a call-graph cycle — a
//! direct self-call (`fib` → `fib`) or a mutual / transitive cycle
//! (`a` → `b` → `a`) — MUST declare a recursion-depth bound (`fn rec<N>`), so
//! the compiler can size the call stack ahead of time and reject unbounded
//! recursion at compile time (never discover a stack overflow under load). This
//! module is the pure, exactly-testable core of that rule.
//!
//! It operates on an abstract [`RecGraph`] (each node = one function, carrying
//! its declared `rec<N>` depth if any and the indices of the functions it
//! directly calls) and returns a [`RecursionReport`] naming:
//!
//! - **unbounded cycles** — a cycle none of whose members declares a `rec<N>`
//!   bound. The driver turns each into an **E0901** diagnostic citing the
//!   cycle's functions.
//! - **spurious `rec`s** — a function that declares `rec<N>` but is in **no**
//!   cycle (its bound guards nothing). Under the no-warnings rule
//!   (the no-warnings rule) this is a hard **E0902**, not a warning: a
//!   `rec<N>` that reserves frames for recursion that cannot happen is dead,
//!   misleading arena budget, so the disciplined outcome is to reject it and
//!   make the author delete the marker.
//!
//! # Why indices, not names
//!
//! The algorithm is name-free (nodes are indices) so it is unit-testable with
//! hand-built graphs and independent of the interner. The driver holds a
//! parallel table of names / spans and renders the diagnostics from the returned
//! index sets — the same split `arena_size::CallGraph` uses.
//!
//! # Scope: cycles are intra-module
//!
//! A **cross-module** function cycle is impossible without a **module**
//! dependency cycle, which the linker already rejects as **E0601**
//! (`ck_resolve::graph`). So a function-call cycle is necessarily *within one
//! module*, and the driver runs this check per module. (Documented in
//! `docs/impl/memory-model/arenas.md` and `docs/errors/E0901.md`.)

/// One function in a [`RecGraph`]: its declared `rec<N>` depth (if any) and the
/// indices of the functions it directly calls. Self-recursion is the edge
/// `callees` containing this node's own index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecNode {
    /// The declared recursion-depth bound `N` from a `fn rec<N>` marker, or
    /// `None` for a plain `fn`. The value is not used by the *safety* check
    /// (presence is what matters); the *sizing* pass reads it separately
    /// ([`crate::deepest_chain_rec`]).
    pub declared_depth: Option<u64>,
    /// The indices (into [`RecGraph::nodes`]) of this function's direct callees.
    pub callees: Vec<usize>,
}

/// A function call graph for the recursion-safety check. Index-keyed and
/// name-free (see the module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecGraph {
    /// The graph's nodes; edges reference these by index.
    pub nodes: Vec<RecNode>,
}

impl RecGraph {
    /// An empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a node with declared depth `declared_depth` and direct callee indices
    /// `callees`, returning its index.
    pub fn add_node(&mut self, declared_depth: Option<u64>, callees: Vec<usize>) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(RecNode {
            declared_depth,
            callees,
        });
        idx
    }
}

/// The outcome of [`analyze_recursion`]: the two rule violations, by node index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecursionReport {
    /// Each unbounded cycle, as its member node indices (sorted). A cycle is a
    /// recursive strongly-connected component (size > 1, or a single node with a
    /// self-edge) none of whose members declares `rec<N>` → **E0901**.
    pub unbounded_cycles: Vec<Vec<usize>>,
    /// Each node that declares `rec<N>` but is in no cycle → **E0902** (a
    /// `rec<N>` bound that guards no recursion).
    pub spurious_recs: Vec<usize>,
}

impl RecursionReport {
    /// Whether no rule was violated (the graph is recursion-safe).
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.unbounded_cycles.is_empty() && self.spurious_recs.is_empty()
    }
}

/// Analyze `graph` for the recursion-safety rule: find every cycle and require
/// each to declare a `rec<N>` bound, and flag any `rec<N>` that is in no cycle.
///
/// The cycles are the graph's **strongly-connected components** that are
/// *recursive* — an SCC of more than one node, or a single node with a self-edge
/// (a trivial SCC without a self-loop is not recursion). Computed by Tarjan's
/// algorithm, so mutual and transitive cycles are found exactly and each maximal
/// cycle is reported once.
#[must_use]
pub fn analyze_recursion(graph: &RecGraph) -> RecursionReport {
    let sccs = tarjan_sccs(graph);

    let mut report = RecursionReport::default();
    // A node is "in a cycle" iff its SCC is recursive; a node with a declared
    // bound that is not in any recursive SCC is spurious.
    let mut in_cycle = vec![false; graph.nodes.len()];

    for scc in &sccs {
        if !is_recursive_scc(graph, scc) {
            continue;
        }
        for &n in scc {
            in_cycle[n] = true;
        }
        let bound_declared = scc.iter().any(|&n| graph.nodes[n].declared_depth.is_some());
        if !bound_declared {
            let mut members = scc.clone();
            members.sort_unstable();
            report.unbounded_cycles.push(members);
        }
    }

    for (i, node) in graph.nodes.iter().enumerate() {
        if node.declared_depth.is_some() && !in_cycle[i] {
            report.spurious_recs.push(i);
        }
    }
    report.spurious_recs.sort_unstable();
    // Deterministic order of reported cycles (by their first member).
    report.unbounded_cycles.sort();
    report
}

/// Whether an SCC represents actual recursion: more than one node (a mutual /
/// transitive cycle), or a single node that calls itself (direct recursion). A
/// lone node with no self-edge is a normal, non-recursive function.
fn is_recursive_scc(graph: &RecGraph, scc: &[usize]) -> bool {
    if scc.len() > 1 {
        return true;
    }
    let n = scc[0];
    graph.nodes[n].callees.contains(&n)
}

/// Tarjan's strongly-connected-components algorithm. Returns the SCCs (each a
/// list of node indices). Iterative — an explicit work stack, so a deep call
/// graph cannot overflow the Rust stack while checking for overflow in the
/// analyzed program (the irony would be fitting, but it stays bounded).
fn tarjan_sccs(graph: &RecGraph) -> Vec<Vec<usize>> {
    let n = graph.nodes.len();
    let mut index_of: Vec<Option<u32>> = vec![None; n];
    let mut lowlink: Vec<u32> = vec![0; n];
    let mut on_stack: Vec<bool> = vec![false; n];
    let mut scc_stack: Vec<usize> = Vec::new();
    let mut sccs: Vec<Vec<usize>> = Vec::new();
    let mut next_index: u32 = 0;

    // Each work-stack frame: the node and the index of the next callee to visit.
    let mut work: Vec<(usize, usize)> = Vec::new();

    for start in 0..n {
        if index_of[start].is_some() {
            continue;
        }
        work.push((start, 0));
        while let Some(&(v, ci)) = work.last() {
            if ci == 0 {
                // First visit to `v`: assign its index / lowlink, push to stack.
                index_of[v] = Some(next_index);
                lowlink[v] = next_index;
                next_index += 1;
                scc_stack.push(v);
                on_stack[v] = true;
            }
            let callees = &graph.nodes[v].callees;
            if ci < callees.len() {
                // Advance this frame's cursor before descending.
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
                // Done with `v`: if it roots an SCC, pop the component.
                if lowlink[v] == index_of[v].expect("v is indexed") {
                    let mut component = Vec::new();
                    loop {
                        let w = scc_stack.pop().expect("scc stack non-empty");
                        on_stack[w] = false;
                        component.push(w);
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(component);
                }
                work.pop();
                // Propagate `v`'s lowlink up to its parent, if any.
                if let Some(&(parent, _)) = work.last() {
                    lowlink[parent] = lowlink[parent].min(lowlink[v]);
                }
            }
        }
    }
    sccs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a graph from `(depth, callees)` rows.
    fn graph(rows: &[(Option<u64>, &[usize])]) -> RecGraph {
        let mut g = RecGraph::new();
        for (d, cs) in rows {
            g.add_node(*d, cs.to_vec());
        }
        g
    }

    #[test]
    fn acyclic_graph_has_no_cycles_and_no_spurious() {
        // 0 → 1 → 2, a straight chain — no recursion anywhere.
        let g = graph(&[(None, &[1]), (None, &[2]), (None, &[])]);
        let r = analyze_recursion(&g);
        assert!(r.is_clean(), "{r:?}");
    }

    #[test]
    fn direct_self_recursion_without_bound_is_an_unbounded_cycle() {
        // fib → fib, no `rec<N>`.
        let g = graph(&[(None, &[0])]);
        let r = analyze_recursion(&g);
        assert_eq!(r.unbounded_cycles, vec![vec![0]]);
        assert!(r.spurious_recs.is_empty());
    }

    #[test]
    fn direct_self_recursion_with_bound_is_clean() {
        // fn rec<10> fib → fib.
        let g = graph(&[(Some(10), &[0])]);
        let r = analyze_recursion(&g);
        assert!(r.is_clean(), "{r:?}");
    }

    #[test]
    fn mutual_recursion_without_bound_is_an_unbounded_cycle() {
        // a → b → a.
        let g = graph(&[(None, &[1]), (None, &[0])]);
        let r = analyze_recursion(&g);
        assert_eq!(r.unbounded_cycles, vec![vec![0, 1]]);
    }

    #[test]
    fn mutual_recursion_with_a_bound_on_one_member_is_clean() {
        // a (rec<4>) → b → a: one bound in the cycle satisfies the rule.
        let g = graph(&[(Some(4), &[1]), (None, &[0])]);
        let r = analyze_recursion(&g);
        assert!(r.is_clean(), "{r:?}");
    }

    #[test]
    fn transitive_recursion_without_bound_is_one_cycle() {
        // a → b → c → a: a single 3-member cycle, reported once.
        let g = graph(&[(None, &[1]), (None, &[2]), (None, &[0])]);
        let r = analyze_recursion(&g);
        assert_eq!(r.unbounded_cycles, vec![vec![0, 1, 2]]);
    }

    #[test]
    fn transitive_recursion_with_a_bound_anywhere_is_clean() {
        // a → b → c (rec<8>) → a.
        let g = graph(&[(None, &[1]), (None, &[2]), (Some(8), &[0])]);
        let r = analyze_recursion(&g);
        assert!(r.is_clean(), "{r:?}");
    }

    #[test]
    fn rec_on_a_non_recursive_fn_is_spurious() {
        // fn rec<3> f() calls nothing — the bound guards no recursion.
        let g = graph(&[(Some(3), &[])]);
        let r = analyze_recursion(&g);
        assert_eq!(r.spurious_recs, vec![0]);
        assert!(r.unbounded_cycles.is_empty());
    }

    #[test]
    fn rec_on_a_fn_that_only_calls_others_is_spurious() {
        // f (rec<3>) → g, g → nothing: f is not in a cycle.
        let g = graph(&[(Some(3), &[1]), (None, &[])]);
        let r = analyze_recursion(&g);
        assert_eq!(r.spurious_recs, vec![0]);
    }

    #[test]
    fn two_independent_cycles_are_both_reported() {
        // 0↔1 and 2↔3, neither bounded.
        let g = graph(&[(None, &[1]), (None, &[0]), (None, &[3]), (None, &[2])]);
        let r = analyze_recursion(&g);
        assert_eq!(r.unbounded_cycles, vec![vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn a_non_cycle_edge_out_of_a_cycle_does_not_extend_it() {
        // 0↔1 cycle (unbounded); both also call the leaf 2. The cycle is {0,1}
        // only — 2 is not part of it.
        let g = graph(&[(None, &[1, 2]), (None, &[0]), (None, &[])]);
        let r = analyze_recursion(&g);
        assert_eq!(r.unbounded_cycles, vec![vec![0, 1]]);
        assert!(r.spurious_recs.is_empty());
    }

    #[test]
    fn diamond_is_not_a_cycle() {
        // 0 → {1,2} → 3: a DAG diamond, no recursion.
        let g = graph(&[(None, &[1, 2]), (None, &[3]), (None, &[3]), (None, &[])]);
        let r = analyze_recursion(&g);
        assert!(r.is_clean(), "{r:?}");
    }

    #[test]
    fn deep_chain_does_not_overflow_the_analyzer_stack() {
        // A 100k-node straight chain — the iterative Tarjan must not blow the
        // Rust stack (the recursion-safety check itself stays bounded).
        let mut g = RecGraph::new();
        let len = 100_000usize;
        for i in 0..len {
            let callees = if i + 1 < len { vec![i + 1] } else { vec![] };
            g.add_node(None, callees);
        }
        let r = analyze_recursion(&g);
        assert!(r.is_clean(), "a straight chain has no cycles");
    }
}
