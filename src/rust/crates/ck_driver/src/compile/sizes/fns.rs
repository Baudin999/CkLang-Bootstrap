//! The **function half** of `ckc sizes`: one node per `fn` / `test fn` (impl
//! methods included, which is how an actor's own `spawn` / `receive` / helpers
//! surface after the §2a desugar), each reporting two numbers.
//!
//! Both come from laws that already exist — this module defines neither:
//!
//! - **frame** — `ck_types::frame_size` over the fn's lifted parameter slots:
//!   what one fresh activation reserves.
//! - **stack** — `ck_types::deepest_chain_rec` rooted at the fn: the deepest
//!   reachable call chain, `rec<N>` aware (a bounded cycle reserves
//!   `frame × (N+1)`; an unbounded one is reported unbounded, not sized).
//!
//! The call graph is the same one the recursion-safety query builds: a fn's
//! direct callees are the `Item(Fn)` references its resolved body holds,
//! restricted to this module (a cross-module cycle is impossible — the linker
//! rejects a module cycle as E0601).
//!
//! # What a frame counts, and the ONE term it still does not
//!
//! The owner's law is
//!
//! ```text
//! block_size(chain) = deepest call chain, each frame =
//!     parameters + body locals + body allocations,
//!   allocation sites priced x the loop bound,
//!   a recursive SCC priced x (max N + 1)
//! ```
//!
//! Three of those four terms are folded here today, by laws that already exist:
//!
//! - **parameters + body locals** — `ck_types::frame_size` over
//!   [`crate::compile::typecheck::fn_body_types`]'s `TypeckResults::locals`.
//!   A parameter IS a local: the checker seeds the binder set from the
//!   signature, so one input covers both terms and there is no second list to
//!   add (nor to double-count). Measured across the corpus — 741 fns in 114
//!   apps — `locals.len() >= signature.params.len()` held everywhere.
//! - **the recursive multiplier** — `ck_types::deepest_chain_rec` already
//!   prices a declared `rec<N>` SCC at `frame x (N+1)`.
//!
//! The missing term is **body allocations**. It is not missing for want of a
//! law: `ck_lower::arena::frame_alloc_footprint_with` is that law, and
//! `floor_ir::Body::alloc_factor` is the loop multiplier — probed on
//! `arena_oom`, the list literal's Floor IR node comes back with `factor=2000`,
//! exactly the declared `for i in 0..2000` bound. Two things block reading it
//! from here, both upstream of this module:
//!
//! 1. **the body must lower to Floor IR**, which needs the real per-module
//!    lowering facts (`VariantFacts`, `RecordLayouts`, the §2a seats, the LC6
//!    stamps) this query does not build. With defaults, `algorithms_DFS::visit`
//!    fails `MissingVariantTag` and `algorithms_DFS::size` fails
//!    `LoopUnsupported` — and the second is a real MA1.1 limit, not plumbing;
//! 2. **the allocation node must carry its type.** On `arena_oom` the checker
//!    records the list literal's expression as `Ty::Unknown` even though it
//!    binds the local as `List<i64, 8>`, so the site prices as
//!    `UnboundedReason::UntypedAllocation` — zero bytes, honestly refused.
//!
//! Until both are closed the arena term is **stated as absent** rather than
//! silently omitted: every value this module emits carries [`MEASURED`], the
//! same way an unsizable component's value carries `+ unbounded`.

use std::collections::BTreeMap;

use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_load::LoadedFile;
use ck_resolve::{ResolvedModule, lower_body};
use ck_syntax::{DeclHead, FnDecl, NameToken, child_nodes};
use ck_types::{CallGraph, InternerLayout, Ty, deepest_chain_rec, frame_size};

use super::super::Tables;

use crate::query::{Node, kind};

use super::{FilePlan, size_value, span_in, unbounded_children};

/// The scope disclosure every `fn` value carries: what was measured, stated in
/// the value itself so a reader who never opens this file can tell a real `0 B`
/// from an unmeasured one. See the module docs for why the body is out of
/// reach on this path.
const MEASURED: &str = " (frame slots; body allocations not counted)";

/// A frame / stack [`ck_types::TypeSize`] as a node value: the ordinary
/// bounded-plus-`+ unbounded` rendering, then the [`MEASURED`] scope. Both are
/// part of the same honesty rule — the first refuses to invent the bytes it
/// cannot bound, the second refuses to imply it looked everywhere.
pub(super) fn measured_value(size: &ck_types::TypeSize) -> String {
    format!("{}{MEASURED}", size_value(size))
}

/// One planned function node.
pub(super) struct FnPlan {
    kind: &'static str,
    label: String,
    span: ck_span::Span,
    /// The fn's frame slots: every local the checker bound in its body,
    /// parameters included.
    locals: Vec<Ty>,
    /// The declared `rec<N>` depth bound, if any.
    depth: Option<u64>,
    /// Direct same-module callees, as indices into this file's plan list.
    callees: Vec<usize>,
    /// Whether the §2a desugar declared this fn rather than the author
    /// (`ck_load::Expansions::is_generated_fn`).
    generated: bool,
}

/// Plan every `fn`, `test fn` and impl method of `f`, in source order.
pub(super) fn plan(
    f: &LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    tables: &Tables,
    interner: &mut Interner,
) -> Vec<FnPlan> {
    let rows = collect_rows(f, scope, interner);
    let index_of: BTreeMap<FnId, usize> =
        rows.iter().enumerate().map(|(i, r)| (r.fn_id, i)).collect();
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(FnPlan {
            kind: r.kind,
            label: r.label.clone(),
            span: r.span,
            locals: body_locals(f, scope, resolved, tables, r, interner),
            depth: r.decl.recursion_depth(&f.src),
            callees: super::super::recursion::same_module_callees(r.fn_id, resolved, &index_of),
            generated: f.expansions.is_generated_fn(r.span.start.to_usize()),
        });
    }
    out
}

/// One fn's **frame slots**: every local the type checker bound in its body,
/// parameters included (a parameter IS a local — `check_fn_body` seeds the
/// binder set with the signature, which the `algorithms_DFS` probe confirms:
/// `fn colour(w: Walk, n: Int)` reports exactly `[Walk, i64]`, and a niladic
/// `fn fresh()` reports none). Ordered by [`ck_hir::LocalId`], because
/// `TypeckResults::locals` is a hash map and this report is byte-reproducible.
///
/// Empty when the fn has no resolved body or no lifted signature — both already
/// diagnosed upstream, and both cases where inventing a slot list would be a
/// guess.
fn body_locals(
    f: &LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    tables: &Tables,
    row: &Row<'_>,
    interner: &mut Interner,
) -> Vec<Ty> {
    let Some(&idx) = resolved.bodies_by_fn.get(&row.fn_id) else {
        return Vec::new();
    };
    let Some(body_node) = row.decl.body() else {
        return Vec::new();
    };
    let resolved_body = &resolved.bodies[idx];
    let hir = lower_body(body_node, resolved_body, &f.src, interner);
    let types = super::super::typecheck::fn_body_types(
        row.decl,
        &hir,
        resolved_body,
        row.fn_id,
        tables,
        &f.src,
        scope,
        interner,
    );
    let mut slots: Vec<(ck_hir::LocalId, Ty)> = types.locals.into_iter().collect();
    slots.sort_by_key(|(id, _)| id.0);
    slots.into_iter().map(|(_, ty)| ty).collect()
}

/// One declared function, before its signature and callees are attached.
struct Row<'a> {
    fn_id: FnId,
    kind: &'static str,
    label: String,
    span: ck_span::Span,
    decl: FnDecl<'a>,
}

/// Every function declaration of the page, in source order: top-level `fn`s,
/// top-level `test fn`s, and each `impl` block's methods (which is where an
/// actor's own functions live after the §2a desugar).
fn collect_rows<'a>(
    f: &'a LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Vec<Row<'a>> {
    let mut out = Vec::new();
    for node in child_nodes(&f.tree) {
        match DeclHead::from_node(node) {
            Some(DeclHead::Fn(d)) => {
                out.extend(scope_row(f, scope, interner, d, kind::FN, "fn", ""));
            }
            Some(DeclHead::Test(t)) => {
                if let Some(inner) = t.inner_fn() {
                    out.extend(scope_row(
                        f,
                        scope,
                        interner,
                        inner,
                        kind::TEST,
                        "test fn",
                        "",
                    ));
                }
            }
            Some(DeclHead::Impl(i)) => {
                let prefix = i
                    .trait_name()
                    .map_or_else(String::new, |n| format!("{}::", n.text(&f.src)));
                for method in i.methods() {
                    out.extend(impl_row(f, interner, method, &prefix));
                }
            }
            _ => {}
        }
    }
    out
}

/// A function that entered module scope under its own name (`fn` / `test fn`).
fn scope_row<'a>(
    f: &'a LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    decl: FnDecl<'a>,
    node_kind: &'static str,
    keyword: &str,
    prefix: &str,
) -> Option<Row<'a>> {
    let name = decl.name()?;
    let text = name.text(&f.src);
    let sym = interner.intern(text);
    let ItemRef::Fn(fn_id) = scope.lookup(sym)?.item else {
        return None;
    };
    Some(Row {
        fn_id,
        kind: node_kind,
        label: format!("{keyword} {prefix}{text}"),
        span: name.span,
        decl,
    })
}

/// An `impl` block's method: anonymous in module scope, but carrying the
/// `FnId` N1 minted for it, looked up by its name span (T-1b).
fn impl_row<'a>(
    f: &'a LoadedFile,
    interner: &Interner,
    decl: FnDecl<'a>,
    prefix: &str,
) -> Option<Row<'a>> {
    let name: NameToken = decl.name()?;
    let fn_id = interner.impl_method_fn(name.span)?;
    Some(Row {
        fn_id,
        kind: kind::FN,
        label: format!("fn {prefix}{}", name.text(&f.src)),
        span: name.span,
        decl,
    })
}

/// The heading the §2a desugar's own functions are collected under, so the
/// author's page reads as the author's page.
pub(super) const GENERATED_LABEL: &str =
    "generated by the actor desugar (not declared in this file)";

/// Render every planned function of a file, in two groups: the fns the author
/// declared, in source order, then — under one [`GENERATED_LABEL`] heading —
/// the ones the §2a expansion added.
///
/// They are **grouped, not dropped**. Every one of them is real code that runs
/// and really occupies the deepest call chain (`ck_drain` alone is 90 bytes of
/// `counter`'s), so hiding them would under-report the program, which is the
/// one thing a size tool must never do. But listing them flat, on the author's
/// own page, claims the author wrote them. Grouping keeps every byte and gives
/// up neither truth: one extra line per file, not one per function.
///
/// The call graph spans BOTH groups — an authored fn's chain runs through the
/// generated lifecycle and back, and cutting the graph at the group boundary
/// would silently shorten it.
pub(super) fn render_all(file: &FilePlan<'_>, layout: &InternerLayout<'_>) -> Vec<Node> {
    let frames: Vec<_> = file
        .fns
        .iter()
        .map(|p| frame_size(&p.locals, layout))
        .collect();
    let mut graph = CallGraph::new();
    for (p, frame) in file.fns.iter().zip(&frames) {
        graph.add_rec_node(frame.clone(), p.callees.clone(), p.depth);
    }

    let mut authored = Vec::new();
    let mut generated = Node::new(kind::GENERATED, GENERATED_LABEL);
    for (i, p) in file.fns.iter().enumerate() {
        let node = render_one(file, p, &deepest_chain_rec(&graph, i), &frames[i]);
        if p.generated {
            generated.push(node);
        } else {
            authored.push(node);
        }
    }
    if !generated.children.is_empty() {
        authored.push(generated);
    }
    authored
}

/// One function's node: its two numbers, its declared `rec<N>` bound, and every
/// component the chain could not bound.
fn render_one(
    file: &FilePlan<'_>,
    p: &FnPlan,
    stack: &ck_types::TypeSize,
    frame: &ck_types::TypeSize,
) -> Node {
    let mut node = Node::new(p.kind, p.label.clone())
        .with_value(measured_value(stack))
        .with_span(span_in(file, p.span));
    node.push(Node::new(kind::REGION, "frame (this activation)").with_value(measured_value(frame)));
    node.push(
        Node::new(kind::REGION, "stack (deepest call chain)").with_value(measured_value(stack)),
    );
    if let Some(n) = p.depth {
        node.push(Node::new(
            kind::NOTE,
            format!("rec<{n}>: a bounded cycle reserves frame x (N+1)"),
        ));
    }
    unbounded_children(&stack.unbounded, &mut node);
    node
}
