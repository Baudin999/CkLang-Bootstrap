//! The **function half** of `ckc sizes`: one node per `fn` / `test fn` (impl
//! methods included, which is how an actor's own `spawn` / `receive` / helpers
//! surface after the §2a desugar), each reporting two numbers.
//!
//! Both come from laws that already exist — this module defines neither:
//!
//! - **frame** — what one fresh activation reserves: `ck_types::frame_size`
//!   over every slot the body binds, plus what the body allocates.
//! - **stack** — `ck_types::deepest_chain_rec` rooted at the fn: the deepest
//!   reachable call chain, `rec<N>` aware (a bounded cycle reserves
//!   `frame × (N+1)`; an unbounded one is reported unbounded, not sized).
//!
//! The call graph is the same one the recursion-safety query builds: a fn's
//! direct callees are the `Item(Fn)` references its resolved body holds,
//! restricted to this module (a cross-module cycle is impossible — the linker
//! rejects a module cycle as E0601).
//!
//! # What a frame counts — the owner's law, folded from parts that existed
//!
//! ```text
//! block_size(chain) = deepest call chain, each frame =
//!     parameters + body locals + body allocations,
//!   allocation sites priced x the loop bound,
//!   a recursive SCC priced x (max N + 1)
//! ```
//!
//! Every term is a fold this module *calls*; it defines none of them:
//!
//! - **parameters + body locals** — `ck_types::frame_size` over
//!   [`crate::compile::typecheck::fn_body_types`]'s `TypeckResults::locals`.
//!   A parameter IS a local (the checker seeds the binder set from the
//!   signature), so ONE input covers both terms — nothing to add twice.
//!   Swept when this input was widened — 741 fns across the 114 apps that then
//!   reached the query — `locals >= params` held everywhere, 0 violations, so
//!   widening it can only add slots, never lose one. (The app count is lower
//!   today: the same commit moved the precondition up to the type cascade.)
//! - **body allocations, loop-scaled** — `ck_lower::arena`'s FS5.1
//!   body-allocation analysis over the fn's Floor IR ([`super::allocs`]).
//!   `Body::alloc_factor` is the MA1.2 multiplier and nested loops multiply,
//!   so `for i in 0..2000 { … }` prices its site at x2000 with no arithmetic
//!   here.
//! - **the recursive multiplier** — `ck_types::deepest_chain_rec` prices a
//!   declared `rec<N>` SCC at `frame x (N+1)` and takes the deepest chain.
//!
//! # Nothing is assumed where something is unknown
//!
//! Two things can leave a term unmeasurable, and both are *reported*, never
//! defaulted to zero — a `0` would claim "allocates nothing", which is a
//! different statement from "we could not price this":
//!
//! - a body the pass refuses (`UnboundedReason::UnlowerableBody`, naming the
//!   `LowerError` variant);
//! - a site whose value type the checker left `Unknown`
//!   (`UnboundedReason::UntypedAllocation`).
//!
//! Swept over the 106 corpus apps this query answers for, that is 4 fns out of
//! 834 — two refused bodies (`let_destructure`, `let_destructure_wide`) and two
//! untyped sites (`arena_oom`, `for_loop`); every other frame is a complete
//! number. The value carries [`MEASURED`] so a reader knows which terms it is
//! composed of without opening this file.

use std::collections::BTreeMap;

use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_load::LoadedFile;
use ck_resolve::{ResolvedModule, lower_body};
use ck_syntax::{DeclHead, FnDecl, NameToken, child_nodes};
use ck_types::{CallGraph, InternerLayout, Ty, deepest_chain_rec, frame_size};

use super::super::Tables;
use super::allocs;

use crate::query::{Node, kind};

use super::{FilePlan, size_value, span_in, unbounded_children};

/// The scope disclosure every `fn` value carries: which terms the number is
/// composed of, stated in the value itself so a reader who never opens this file
/// knows what a `0 B` means. It names both halves of the frame — a bare total
/// would leave the reader guessing which of the owner's terms it covered.
const MEASURED: &str = " (frame slots + body allocations)";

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
    /// The fn's Floor IR, kept from phase A so phase B can price what it
    /// allocates ([`super::allocs`]). `None` for a declaration with no body.
    floor: Option<allocs::LoweredBody>,
}

/// Plan every `fn`, `test fn` and impl method of `f`, in source order.
pub(super) fn plan(
    f: &LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    ctx: (&allocs::LowerInputs, &allocs::FileFacts, &Tables),
    interner: &mut Interner,
) -> Vec<FnPlan> {
    let rows = collect_rows(f, scope, interner);
    let index_of: BTreeMap<FnId, usize> =
        rows.iter().enumerate().map(|(i, r)| (r.fn_id, i)).collect();
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let (locals, floor) = frame_of(f, scope, resolved, ctx, r, interner);
        out.push(FnPlan {
            kind: r.kind,
            label: r.label.clone(),
            span: r.span,
            locals,
            depth: r.decl.recursion_depth(&f.src),
            callees: super::super::recursion::same_module_callees(r.fn_id, resolved, &index_of),
            generated: f.expansions.is_generated_fn(r.span.start.to_usize()),
            floor,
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
fn frame_of(
    f: &LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    ctx: (&allocs::LowerInputs, &allocs::FileFacts, &Tables),
    row: &Row<'_>,
    interner: &mut Interner,
) -> (Vec<Ty>, Option<allocs::LoweredBody>) {
    let Some(&idx) = resolved.bodies_by_fn.get(&row.fn_id) else {
        return (Vec::new(), None);
    };
    let Some(body_node) = row.decl.body() else {
        return (Vec::new(), None);
    };
    let resolved_body = &resolved.bodies[idx];
    let hir = lower_body(body_node, resolved_body, &f.src, interner);
    let types = super::super::typecheck::fn_body_types(
        row.decl,
        &hir,
        resolved_body,
        row.fn_id,
        ctx.2,
        &f.src,
        scope,
        interner,
    );
    let floor = allocs::lower(
        f,
        scope,
        row.decl,
        (&hir, &types, resolved_body),
        ctx,
        interner,
    );
    let mut slots: Vec<(ck_hir::LocalId, Ty)> = types.locals.into_iter().collect();
    slots.sort_by_key(|(id, _)| id.0);
    (slots.into_iter().map(|(_, ty)| ty).collect(), floor)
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
pub(super) fn render_all(
    file: &FilePlan<'_>,
    inputs: &allocs::LowerInputs,
    layout: &InternerLayout<'_>,
) -> Vec<Node> {
    // A frame is its slots PLUS what its body puts in the arena — the owner's
    // law, and two existing folds: `frame_size` over the checked locals and
    // `ck_lower`'s body-allocation walk (loop-scaled) over the Floor IR.
    let frames: Vec<_> = file
        .fns
        .iter()
        .map(|p| {
            let mut frame = frame_size(&p.locals, layout);
            frame.combine(allocs::footprint(p.floor.as_ref(), inputs, layout));
            frame
        })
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
