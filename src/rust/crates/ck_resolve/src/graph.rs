//! Slice L5 — the module dependency graph and cycle detection.
//!
//! [`build_module_graph`] is the linker's second table (after the L4 module
//! table): it walks every module's bodies for **cross-module references** —
//! qualified path heads (`Geometry::double`, `Log::info`) — classifies each
//! head with the same check N4 uses ([`classify_head`](crate::paths::classify_head)),
//! and records a module → module edge for every head that names *another*
//! module. From those edges it produces two things
//! (`docs/impl/module-system/README.md#the-tables-name-resolution-reads`):
//!
//! - a **resolution order** — each module appears after every module it
//!   depends on (a dependency-first order; for an acyclic closure a valid
//!   topological sort, the order N4 walks);
//! - **cycle detection** — a strongly-reachable back-edge means the closure has
//!   a `A → B → A` cycle → **E0601**, naming the full cycle.
//!
//! Edges are value-position only: a qualified `PathExpr` appears solely in
//! expression bodies (a type-position path is a `TypeExpr`, not resolved yet),
//! so the graph sees exactly the cross-module references N4 resolves. A head
//! that is a same-module type (a deferred `Color::Red` variant access) or an
//! effect / unresolved name carries no module edge — the precise classification
//! is shared with N4 so the two passes never disagree on what a head names.

use std::collections::{BTreeMap, BTreeSet};

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleId};
use ck_span::Span;
use ck_syntax::{Expr, NameToken, SyntaxNode, child_nodes, classify_expr};

use crate::ProjectModuleTable;
use crate::paths::{HeadKind, classify_head};

/// The module dependency graph (**L5** output): for each module the modules it
/// references, and a dependency-first resolution order over the whole closure.
/// Built once per build by [`build_module_graph`], alongside the L4 module
/// table; N4 walks the (already cycle-checked) graph.
#[derive(Debug, Default)]
pub struct ModuleGraph {
    /// `from` → the modules it references, sorted and deduplicated. A module
    /// with no cross-module references has no entry (its slice is empty).
    edges: BTreeMap<ModuleId, Vec<ModuleId>>,
    /// Every module, ordered so each appears after all it depends on. For an
    /// acyclic closure this is a valid topological order; with a cycle present
    /// it is still deterministic but no longer a topological sort (a cycle has
    /// none) — the cycle itself is reported as E0601.
    order: Vec<ModuleId>,
}

impl ModuleGraph {
    /// The modules `module` directly references, sorted by [`ModuleId`]. Empty
    /// for a module with no cross-module references (or an unknown handle).
    #[must_use]
    pub fn dependencies(&self, module: ModuleId) -> &[ModuleId] {
        self.edges
            .get(&module)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The dependency-first resolution order over every module in the closure.
    #[must_use]
    pub fn order(&self) -> &[ModuleId] {
        &self.order
    }

    /// Whether the graph holds no modules.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

/// One module plus the `(tree, source)` of each of its files — the linker's
/// per-module view, fed to [`build_module_graph`] to mine cross-module edges.
pub(crate) struct GraphUnit<'a> {
    pub module: ModuleId,
    pub files: Vec<(&'a SyntaxNode, &'a str)>,
}

/// The graph plus every **E0601** raised detecting cycles in it.
pub(crate) struct GraphResult {
    pub graph: ModuleGraph,
    pub diagnostics: Vec<Diagnostic>,
}

/// Build the dependency graph over `units`, resolving each qualified path head
/// against `modules` to find cross-module edges, then detecting cycles.
pub(crate) fn build_module_graph(
    modules: &ProjectModuleTable,
    units: &[GraphUnit<'_>],
    interner: &mut Interner,
) -> GraphResult {
    let mut builder = GraphBuilder::new();
    for unit in units {
        builder.add_node(unit.module);
        let Some(scope) = modules.scope(unit.module) else {
            continue;
        };
        for &(tree, src) in &unit.files {
            for head in qualified_path_heads(tree) {
                let sym = interner.intern(head.text(src));
                if let HeadKind::Module(other) = classify_head(scope, modules, sym)
                    && other != unit.module
                {
                    builder.add_edge(unit.module, other, head.span);
                }
            }
        }
    }
    builder.finish(interner)
}

/// Collect the head token of every *qualified* value-position path in `tree`.
/// A single-segment path is a local/item reference (no module edge); only a
/// `::`-spanning path heads a cross-module reference.
fn qualified_path_heads(tree: &SyntaxNode) -> Vec<NameToken> {
    let mut heads = Vec::new();
    collect_qualified_heads(tree, &mut heads);
    heads
}

fn collect_qualified_heads(node: &SyntaxNode, heads: &mut Vec<NameToken>) {
    // A `config` block names the roots (`init: Setup::measure`); it is read by
    // the driver, not run by the manifest, so it is no dependency of `Project`.
    if node.kind == ck_syntax::SyntaxKind::ConfigBlock {
        return;
    }
    if let Expr::Reference(path) = classify_expr(node)
        && path.is_qualified()
        && let Some(head) = path.head()
    {
        heads.push(head);
    }
    for child in child_nodes(node) {
        collect_qualified_heads(child, heads);
    }
}

/// Accumulates the directed edge set, then runs cycle detection + ordering.
/// Edges keep the span of their *first* reference, so an E0601 can point at the
/// reference that closes the cycle.
#[derive(Default)]
struct GraphBuilder {
    nodes: BTreeSet<ModuleId>,
    edges: BTreeMap<ModuleId, BTreeMap<ModuleId, Span>>,
}

impl GraphBuilder {
    fn new() -> Self {
        Self::default()
    }

    fn add_node(&mut self, module: ModuleId) {
        self.nodes.insert(module);
    }

    fn add_edge(&mut self, from: ModuleId, to: ModuleId, at: Span) {
        self.nodes.insert(from);
        self.nodes.insert(to);
        self.edges.entry(from).or_default().entry(to).or_insert(at);
    }

    fn finish(self, interner: &Interner) -> GraphResult {
        let (order, diagnostics) = CycleSearch::new(&self.edges, &self.nodes, interner).run();
        let edges = self
            .edges
            .iter()
            .map(|(&from, tos)| (from, tos.keys().copied().collect()))
            .collect();
        GraphResult {
            graph: ModuleGraph { edges, order },
            diagnostics,
        }
    }
}

/// DFS state for cycle detection. A standard three-colour walk: a back-edge to
/// a node still on the recursion stack (grey) closes a cycle; the finish
/// (post-) order, with dependencies finishing first, is the resolution order.
struct CycleSearch<'a> {
    adjacency: &'a BTreeMap<ModuleId, BTreeMap<ModuleId, Span>>,
    interner: &'a Interner,
    color: BTreeMap<ModuleId, Color>,
    stack: Vec<ModuleId>,
    postorder: Vec<ModuleId>,
    diagnostics: Vec<Diagnostic>,
    /// Cycles already reported, keyed by their sorted member set, so one
    /// maximal cycle is named once however many back-edges close it.
    seen: BTreeSet<Vec<u32>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Color {
    White,
    Gray,
    Black,
}

impl<'a> CycleSearch<'a> {
    fn new(
        adjacency: &'a BTreeMap<ModuleId, BTreeMap<ModuleId, Span>>,
        nodes: &BTreeSet<ModuleId>,
        interner: &'a Interner,
    ) -> Self {
        Self {
            adjacency,
            interner,
            color: nodes.iter().map(|&n| (n, Color::White)).collect(),
            stack: Vec::new(),
            postorder: Vec::new(),
            diagnostics: Vec::new(),
            seen: BTreeSet::new(),
        }
    }

    /// Visit every node (in sorted order, for determinism), then return the
    /// resolution order and the E0601 diagnostics raised.
    fn run(mut self) -> (Vec<ModuleId>, Vec<Diagnostic>) {
        let nodes: Vec<ModuleId> = self.color.keys().copied().collect();
        for node in nodes {
            if self.color[&node] == Color::White {
                self.visit(node);
            }
        }
        (self.postorder, self.diagnostics)
    }

    fn visit(&mut self, u: ModuleId) {
        self.color.insert(u, Color::Gray);
        self.stack.push(u);
        let neighbors: Vec<(ModuleId, Span)> = self
            .adjacency
            .get(&u)
            .into_iter()
            .flatten()
            .map(|(&v, &span)| (v, span))
            .collect();
        for (v, span) in neighbors {
            match self.color.get(&v).copied().unwrap_or(Color::White) {
                Color::White => self.visit(v),
                Color::Gray => self.record_cycle(v, span),
                Color::Black => {} // a forward / cross edge closes no cycle.
            }
        }
        self.stack.pop();
        self.color.insert(u, Color::Black);
        self.postorder.push(u);
    }

    /// A back-edge to `back_to` (still on the stack) closes the cycle that is
    /// the stack slice from `back_to` to the current top; `closing` is the
    /// reference that made the edge. Report it once per distinct member set.
    fn record_cycle(&mut self, back_to: ModuleId, closing: Span) {
        let pos = self
            .stack
            .iter()
            .position(|&m| m == back_to)
            .expect("a grey node is on the stack");
        let cycle = self.stack[pos..].to_vec();
        let mut key: Vec<u32> = cycle.iter().map(|m| m.0).collect();
        key.sort_unstable();
        if self.seen.insert(key) {
            self.diagnostics
                .push(module_cycle(&cycle, closing, self.interner));
        }
    }
}

/// Build the **E0601** diagnostic. `cycle` is `[v, …, u]` where the closing
/// edge runs `u → v`, so the rendered path reads `v → … → u → v`; the primary
/// span is the reference that closes it.
fn module_cycle(cycle: &[ModuleId], at: Span, interner: &Interner) -> Diagnostic {
    let names: Vec<&str> = cycle
        .iter()
        .map(|&m| interner.resolve(interner.module_data(m).name))
        .collect();
    let path = format!(
        "{joined} → {first}",
        joined = names.join(" → "),
        first = names[0]
    );
    Diagnostic::error("E0601", format!("module dependency cycle: {path}"), at)
}

#[cfg(test)]
mod tests {
    use crate::{FileRole, LinkedProject, ModuleFile, link_project};
    use ck_hir::Interner;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;
    use ck_syntax::SyntaxNode;

    /// Parse and link a multi-file project, returning the linked result (whose
    /// `graph` field is the L5 output) and the shared interner.
    fn link(files: &[(FileRole, &str)]) -> (LinkedProject, Interner) {
        let trees: Vec<SyntaxNode> = files
            .iter()
            .enumerate()
            .map(|(i, (_, src))| {
                let file = FileId(u32::try_from(i).expect("test file index"));
                parse(file, lex(file, src)).tree
            })
            .collect();
        let mut interner = Interner::new();
        let linked = link_project(
            trees.iter().enumerate().map(|(i, tree)| ModuleFile {
                tree,
                src: files[i].1,
                role: files[i].0,
            }),
            &mut interner,
        );
        (linked, interner)
    }

    /// The module names in `ids`, in order — a readable assertion target.
    fn names<'a>(ids: &[ck_hir::ModuleId], interner: &'a Interner) -> Vec<&'a str> {
        ids.iter()
            .map(|&m| interner.resolve(interner.module_data(m).name))
            .collect()
    }

    #[test]
    fn acyclic_closure_orders_dependencies_before_dependents() {
        // `App` calls `Geometry::double`, so App → Geometry; the resolution
        // order puts the dependency (Geometry) before the dependent (App).
        let geometry = (
            FileRole::Header,
            "mod Geometry\n\nfn double(n: Int) -> Int { n + n }\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Int { Geometry::double(21) }\n",
        );
        let (linked, mut interner) = link(&[geometry, app]);
        assert!(linked.diagnostics.is_empty(), "{:?}", linked.diagnostics);
        assert_eq!(names(linked.graph.order(), &interner), ["Geometry", "App"]);

        let app_id = linked.modules.module(interner.intern("App")).expect("App");
        let geo_id = linked
            .modules
            .module(interner.intern("Geometry"))
            .expect("Geometry");
        assert_eq!(
            linked.graph.dependencies(app_id),
            [geo_id],
            "App → Geometry"
        );
        assert!(
            linked.graph.dependencies(geo_id).is_empty(),
            "Geometry is a leaf"
        );
    }

    #[test]
    fn two_module_cycle_fires_e0601_naming_the_full_cycle() {
        // `A` calls `B::b` and `B` calls `A::a`: a 2-module cycle. (Both are
        // public, so N4 would be clean; the linker reports the cycle.)
        let a_h = (FileRole::Header, "mod A\n\nfn a() -> Int\n");
        let a_i = (FileRole::Impl, "mod A\n\nfn a() -> Int { B::b() }\n");
        let b_h = (FileRole::Header, "mod B\n\nfn b() -> Int\n");
        let b_i = (FileRole::Impl, "mod B\n\nfn b() -> Int { A::a() }\n");
        let (linked, _) = link(&[a_h, a_i, b_h, b_i]);
        let cycles: Vec<_> = linked
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0601")
            .collect();
        assert_eq!(cycles.len(), 1, "one cycle: {:?}", linked.diagnostics);
        assert!(
            cycles[0].message.contains("A → B → A"),
            "names the full cycle: {}",
            cycles[0].message
        );
    }

    #[test]
    fn three_module_cycle_is_reported_once() {
        // A → B → C → A: a single maximal cycle, named once however many
        // back-edges the DFS could close it through.
        let a = (FileRole::Impl, "mod A\n\nfn a() -> Int { B::b() }\n");
        let b = (FileRole::Impl, "mod B\n\nfn b() -> Int { C::c() }\n");
        let c = (FileRole::Impl, "mod C\n\nfn c() -> Int { A::a() }\n");
        let (linked, _) = link(&[a, b, c]);
        let cycles: Vec<_> = linked
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0601")
            .collect();
        assert_eq!(cycles.len(), 1, "one cycle: {:?}", linked.diagnostics);
        assert!(
            cycles[0].message.contains("A → B → C → A"),
            "{}",
            cycles[0].message
        );
    }

    #[test]
    fn same_module_qualified_reference_is_not_a_self_edge() {
        // `M::helper` from inside `M` is a same-module reference, not a
        // dependency edge — the graph has no self-loops, so no cycle.
        let m = (
            FileRole::Impl,
            "mod M\n\nfn helper() -> Int { 0 }\n\nfn run() -> Int { M::helper() }\n",
        );
        let (linked, mut interner) = link(&[m]);
        assert!(
            linked.diagnostics.iter().all(|d| d.code != "E0601"),
            "no cycle: {:?}",
            linked.diagnostics
        );
        let m_id = linked.modules.module(interner.intern("M")).expect("M");
        assert!(linked.graph.dependencies(m_id).is_empty(), "no self-edge");
    }

    #[test]
    fn variant_access_head_is_not_a_module_edge() {
        // `Color::Red` heads a same-module *type*, so it is a (deferred) variant
        // access — not a cross-module edge — even though it spans `::`.
        let m = (
            FileRole::Impl,
            "mod M\n\ndata Color { Red, Green }\n\nfn f() -> Color { Color::Red }\n",
        );
        let (linked, mut interner) = link(&[m]);
        let m_id = linked.modules.module(interner.intern("M")).expect("M");
        assert!(
            linked.graph.dependencies(m_id).is_empty(),
            "variant access is not an edge"
        );
    }
}
