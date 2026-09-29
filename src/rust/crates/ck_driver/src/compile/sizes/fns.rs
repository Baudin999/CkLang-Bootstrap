//! The **function half** of `ckc sizes`: one node per `fn` / `test fn` (impl
//! methods included, which is how an actor's own `spawn` / `receive` / helpers
//! surface after the §2a desugar), each reporting two numbers.
//!
//! Both come from laws that already exist — this module defines neither:
//!
//! - **frame** — what one fresh activation reserves: the total of
//!   `ck_types::frame_layout` over every slot the body binds, plus what the
//!   body allocates.
//! - **stack** — `ck_types::deepest_chain_rec` rooted at the fn: the deepest
//!   reachable call chain, `rec<N>` aware (a bounded cycle reserves
//!   `frame × (N+1)`; an unbounded one is reported unbounded, not sized).
//!
//! A fn's direct callees are the `Item(Fn)` references its resolved body holds
//! (`recursion::callee_fn_ids`, the one reader of a body's call edges), and the
//! graph spans the **whole closure** — see [`program_graph`]. It is therefore
//! NOT the recursion-safety query's graph, which stays per-module because
//! E0901 reports a cycle against one page's entry list; a deepest call chain is
//! a program question and a per-module graph answered it by stopping early.
//! Cycles across modules cannot arise (the linker rejects a module cycle as
//! E0601), so widening the graph cannot introduce one.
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
//! - **parameters + body locals** — `ck_types::frame_layout`'s total over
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

use std::collections::{BTreeMap, BTreeSet};

use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_load::LoadedFile;
use ck_lower::floor_ir::ExprKind;
use ck_resolve::{ResolvedModule, lower_body};
use ck_syntax::{DeclHead, FnDecl, NameToken, child_nodes};
use ck_types::{
    CallGraph, InternerLayout, Ty, TypeSize, UnboundedReason, deepest_chain_rec, frame_layout,
    trail_depth,
};

use super::super::Tables;
use super::super::mono::PendingStamp;
use super::allocs;
use super::stamps::{Stamps, retarget};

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

/// Which program a fn is the entry of. **One law, no test carve-out**
/// (ruling #41): `ckc test` compiles a freestanding binary, so a test binary is
/// a program and its footprint is priced by the same door as `run`'s. The two
/// are distinguished only so a diagnostic can name the right entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryKind {
    /// The `run` entry — a freestanding `fn main`.
    Run,
    /// A `ckc test` entry — one `test fn`.
    Test,
}

impl EntryKind {
    /// How a diagnostic names this entry's program.
    pub const fn program(self) -> &'static str {
        match self {
            Self::Run => "the program",
            Self::Test => "the test binary",
        }
    }
}

/// One entry point whose composed footprint the compiler could not bound, with
/// the components that defeated it — the door's whole input.
pub struct FootprintFault {
    /// The declaring file, as `load::display_path` renders it — the key the
    /// check pass attributes the diagnostic by (the two passes are separate
    /// loads, so `FileId`s do not compare across them; byte offsets do).
    pub file: String,
    /// The entry as the report names it (`fn main`, `test fn round_trips`).
    pub label: String,
    /// Run entry or test entry.
    pub kind: EntryKind,
    /// The entry declaration's name span, for the diagnostic's primary label.
    pub span: ck_span::Span,
    /// Every component of this entry's composed chain that has no bound.
    pub components: Vec<ck_types::UnboundedComponent>,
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
    /// This fn's own identity, so the closure-wide graph can index it.
    fn_id: FnId,
    /// Set when this fn is a program entry — the roots the E0760 door prices.
    /// `None` for an ordinary fn, whose footprint only matters through the
    /// entries that reach it.
    entry: Option<EntryKind>,
    /// Direct callees as resolver identities — **not** file-local indices.
    /// A program's deepest chain does not stop at a file boundary, so the
    /// edges are resolved against the whole closure in [`program_graph`].
    callee_ids: Vec<FnId>,
    /// Whether the §2a desugar declared this fn rather than the author
    /// (`ck_load::Expansions::is_generated_fn`).
    generated: bool,
    /// The fn's Floor IR, kept from phase A so phase B can price what it
    /// allocates ([`super::allocs`]). `None` for a declaration with no body.
    floor: Option<allocs::LoweredBody>,
    /// A bound template: priced per call on its stamps' rows
    /// ([`super::stamps`]), so its own row carries a bound nobody supplied.
    template: bool,
}

/// Plan every `fn`, `test fn` and impl method of `f`, in source order.
pub(super) fn plan(
    (f, entry): (&LoadedFile, Option<&str>),
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    ctx: (&allocs::LowerInputs, &allocs::FileFacts, &Tables),
    stamps: &mut Stamps,
    interner: &mut Interner,
) -> Vec<FnPlan> {
    let rows = collect_rows(f, scope, interner);
    // The run entry, the fn the loader decided (`config`'s `main`, else
    // `Main::main`) when this page declares it, looked up the way
    // `fn_main.rs` does — not a second name probe invented here. An actor page
    // has no `main`; its roots are `spawn`/`receive`, which need the arena-root
    // marker plan_call_stack owns (ruling #40), so they are not entries YET and
    // this is the gap DET-2's retirement note records.
    let main_id = match entry
        .and_then(|e| scope.lookup(interner.intern(e)))
        .map(|e| e.item)
    {
        Some(ck_hir::ItemRef::Fn(id)) => Some(id),
        _ => None,
    };
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let (locals, floor, calls) = frame_of(f, scope, resolved, ctx, (r, None, stamps), interner);
        out.push(FnPlan {
            kind: r.kind,
            label: r.label.clone(),
            span: r.span,
            locals,
            depth: r.decl.recursion_depth(&f.src),
            fn_id: r.fn_id,
            entry: if r.kind == kind::TEST {
                Some(EntryKind::Test)
            } else if Some(r.fn_id) == main_id {
                Some(EntryKind::Run)
            } else {
                None
            },
            callee_ids: retarget(
                super::super::recursion::callee_fn_ids(r.fn_id, resolved),
                &calls,
            ),
            generated: f.expansions.is_generated_fn(r.span.start.to_usize()),
            floor,
            template: stamps.is_template(r.fn_id),
        });
    }
    out
}

/// Plan each of `pending` whose template `f` declares: the template's body,
/// checked once, then rewritten to the stamp's types ([`Stamps::stamped_types`])
/// and priced as its own row. Its calls run to the stamps they reach, which
/// may mint more; the caller plans those in turn.
pub(super) fn plan_stamps(
    f: &LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    ctx: (&allocs::LowerInputs, &allocs::FileFacts, &Tables),
    (pending, stamps): (&[PendingStamp], &mut Stamps),
    interner: &mut Interner,
) -> Vec<FnPlan> {
    let rows = collect_rows(f, scope, interner);
    let mut out = Vec::new();
    for stamp in pending {
        let Some(r) = rows.iter().find(|r| r.fn_id == stamp.orig) else {
            continue;
        };
        let (locals, floor, calls) =
            frame_of(f, scope, resolved, ctx, (r, Some(stamp), stamps), interner);
        out.push(FnPlan {
            kind: r.kind,
            label: super::stamps::label(&r.label, &stamp.args, interner),
            span: r.span,
            locals,
            depth: r.decl.recursion_depth(&f.src),
            fn_id: stamp.stamped,
            entry: None,
            callee_ids: retarget(
                super::super::recursion::callee_fn_ids(r.fn_id, resolved),
                &calls,
            ),
            generated: f.expansions.is_generated_fn(r.span.start.to_usize()),
            floor,
            template: false,
        });
    }
    out
}

/// One fn's **frame slots** ([`ck_types::TypeckResults::frame_slots`] — the one
/// home of the ordering, shared with the emit path's frame reconciliation) plus
/// its lowered Floor IR.
///
/// Empty when the fn has no resolved body or no lifted signature — both already
/// diagnosed upstream, and both cases where inventing a slot list would be a
/// guess.
fn frame_of(
    f: &LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    ctx: (&allocs::LowerInputs, &allocs::FileFacts, &Tables),
    (row, stamp, stamps): (&Row<'_>, Option<&PendingStamp>, &mut Stamps),
    interner: &mut Interner,
) -> FrameOf {
    let Some(&idx) = resolved.bodies_by_fn.get(&row.fn_id) else {
        return (Vec::new(), None, Vec::new());
    };
    let Some(body_node) = row.decl.body() else {
        return (Vec::new(), None, Vec::new());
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
    let types = match stamp {
        Some(s) => stamps.stamped_types(s, types, &hir, (ctx.2, interner)),
        None => types,
    };
    let current = stamp.map(|s| (s.orig, s.args.as_slice()));
    let calls = stamps.calls(&hir, &types, current, interner);
    let floor = allocs::lower(
        f,
        scope,
        row.decl,
        (&hir, &types, resolved_body),
        ctx,
        interner,
    );
    (types.frame_slots(), floor, calls)
}

/// One body's frame slots, its Floor IR, and the bound stamps it calls.
type FrameOf = (Vec<Ty>, Option<allocs::LoweredBody>, Vec<(FnId, FnId)>);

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
pub(super) fn render_all(file: &FilePlan<'_>, base: usize, program: &ProgramGraph) -> Vec<Node> {
    let mut authored = Vec::new();
    let mut generated = Node::new(kind::GENERATED, GENERATED_LABEL);
    for (i, p) in file.fns.iter().enumerate() {
        let at = base + i;
        let node = render_one(
            file,
            p,
            &deepest_chain_rec(&program.graph, at),
            &program.frames[at],
        );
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

/// The **whole closure's** call graph and every fn's own frame, in one flat
/// numbering: the files in report order, each file's fns in plan order, so a
/// file's block starts at the running total of the blocks before it.
///
/// This exists because a deepest call chain is a program question, not a page
/// question. Building one graph per file silently truncated every chain at the
/// module boundary — `ml_othello`'s `main` (app deleted 2026-08-17; the
/// history stands) reported a fully bounded 11152 B
/// while calling `Othello::apply_move`, whose own row was unbounded — so the
/// query answered "proven" for a program it had not finished looking at.
/// (`plan_determinism.md` §3, ruling #35 (a1): the drop is a bug, and the pins
/// it moves are false proofs being retracted.)
pub(super) struct ProgramGraph {
    graph: CallGraph,
    frames: Vec<TypeSize>,
    /// How many planned fns hold an indirect-call site whose targets the one
    /// producer did not enumerate — see [`indirect_pricing`]. Ruling #46 (2)
    /// refuses a capacity over a graph with invisible edges, so this must be
    /// `0` for a trail capacity to mean anything.
    unpriced_indirect: usize,
}

/// Every entry point whose composed footprint carries an unbounded component.
///
/// This is the E0760 door's input, and it reads the SAME composition the report
/// prints — one analysis, two consumers, so the diagnostic can never disagree
/// with the tree that explains it. An entry with a clean chain contributes
/// nothing; a non-entry fn is never asked, because §1 gates the memory the
/// program can use, not every declaration the project holds (ruling #35 (b):
/// an un-instantiated generic declaration is not memory the program can reach).
pub(super) fn entry_faults(files: &[FilePlan<'_>], program: &ProgramGraph) -> Vec<FootprintFault> {
    let mut out = Vec::new();
    let mut at = 0;
    for file in files {
        for p in &file.fns {
            let i = at;
            at += 1;
            let Some(kind) = p.entry else { continue };
            let chain = deepest_chain_rec(&program.graph, i);
            if chain.unbounded.is_empty() {
                continue;
            }
            out.push(FootprintFault {
                file: file.path.clone(),
                label: p.label.clone(),
                kind,
                span: p.span,
                components: chain.unbounded,
            });
        }
    }
    out
}

/// The **indirect-call target set**: every [`FnId`] the compiler's one
/// `FuncAddr` producer can name.
///
/// There is exactly one producer and it is not a stdlib-name probe.
/// `compile::testfloor` synthesizes `Test::run_one(id, name, FuncAddr(body))`
/// once per hoisted `test fn` (its module docs: *"THE `FuncAddr` PRODUCER LIVES
/// HERE, and it is the only one"*), so the set of addresses that can ever reach
/// a `Floor::call_indirect` **is** the app's `test fn` set. This reads that same
/// fact structurally off the plans (`EntryKind::Test`) rather than keeping a
/// second copy of it — the producer's data threaded outward, with no name in
/// reach.
///
/// When LC8 gives the surface a function value, its producer joins this
/// function; it does not get to bypass it. An address whose target is not
/// enumerated here is priced [`UnboundedReason::IndirectTargetUnknown`] by
/// [`indirect_pricing`].
pub(super) fn indirect_targets(files: &[FilePlan<'_>]) -> BTreeSet<FnId> {
    files
        .iter()
        .flat_map(|f| f.fns.iter())
        .filter(|p| p.entry == Some(EntryKind::Test))
        .map(|p| p.fn_id)
        .collect()
}

/// One planned fn's indirect-call pricing: the extra callee edges its Floor IR
/// justifies, plus the **fail-closed** component for any site the producer did
/// not enumerate.
///
/// Ruling #46 (2)'s binding condition, discharged in the only direction that is
/// honest: an enumerated target becomes a real edge (the address-taking fn is
/// on the stack while the target runs, so the chain through it is a chain), and
/// anything else — an address whose target no producer named, a
/// `CallIndirect` with an empty target set — makes this node unbounded. Never a
/// guessed edge, never a silently shorter chain, never a panic.
fn indirect_pricing(
    floor: Option<&allocs::LoweredBody>,
    targets: &BTreeSet<FnId>,
    index_of: &BTreeMap<FnId, usize>,
) -> (Vec<usize>, TypeSize) {
    let Some(allocs::LoweredBody::Floor(body)) = floor else {
        return (Vec::new(), TypeSize::default());
    };
    let mut edges: Vec<usize> = Vec::new();
    let mut unpriced = false;
    for node in body.iter() {
        match &node.kind {
            ExprKind::FuncAddr { func } if targets.contains(func) => {
                edges.extend(index_of.get(func).copied());
            }
            ExprKind::FuncAddr { .. } => unpriced = true,
            ExprKind::CallIndirect { .. } if targets.is_empty() => unpriced = true,
            ExprKind::CallIndirect { .. } => {
                edges.extend(targets.iter().filter_map(|t| index_of.get(t).copied()));
            }
            _ => {}
        }
    }
    let fault = if unpriced {
        TypeSize::unbounded_component(
            "<indirect>",
            "<call target>",
            UnboundedReason::IndirectTargetUnknown,
        )
    } else {
        TypeSize::default()
    };
    (edges, fault)
}

/// Assemble [`ProgramGraph`] over every planned fn in every file, pricing each
/// body's indirect-call sites against `targets` ([`indirect_targets`]).
pub(super) fn program_graph(
    files: &[FilePlan<'_>],
    inputs: &allocs::LowerInputs,
    layout: &InternerLayout<'_>,
    targets: &BTreeSet<FnId>,
) -> ProgramGraph {
    // One flat index per fn, in the same order the report walks them, so a
    // file's `base` is just the count of the fns before it.
    let mut index_of: BTreeMap<FnId, usize> = BTreeMap::new();
    for (i, p) in files.iter().flat_map(|f| f.fns.iter()).enumerate() {
        index_of.insert(p.fn_id, i);
    }

    let priced: Vec<(Vec<usize>, TypeSize)> = files
        .iter()
        .flat_map(|f| f.fns.iter())
        .map(|p| indirect_pricing(p.floor.as_ref(), targets, &index_of))
        .collect();

    // A frame is its slots PLUS what its body puts in the arena — the owner's
    // law, and two existing folds: `frame_layout` over the checked locals and
    // `ck_lower`'s body-allocation walk (loop-scaled) over the Floor IR. An
    // unpriced indirect site rides the same frame: an edge nobody can see makes
    // the chain through this activation unprovable in BYTES and in FRAMES.
    let frames: Vec<TypeSize> = files
        .iter()
        .flat_map(|f| f.fns.iter())
        .zip(&priced)
        .map(|(p, (_, fault))| {
            let mut frame = frame_layout(&p.locals, layout).size;
            frame.combine(allocs::footprint(p.floor.as_ref(), inputs, layout));
            frame.combine(fault.clone());
            frame
        })
        .collect();

    let mut graph = CallGraph::new();
    let mut unpriced_indirect = 0;
    let plans = files.iter().flat_map(|f| f.fns.iter());
    for ((p, frame), (indirect, fault)) in plans.zip(&frames).zip(&priced) {
        // A callee the closure's plan set does not hold is not an edge we can
        // price — a stdlib fn this query does not report on. It is dropped
        // here, as it always was; what changed is that a callee in ANOTHER
        // APP MODULE is now found instead of silently discarded.
        // The indirect edges are APPENDED, never merged-and-sorted: Tarjan
        // visits callees in order, so re-ordering this list would re-number the
        // SCCs and move the order components are reported in.
        let mut callees: Vec<usize> = p
            .callee_ids
            .iter()
            .filter_map(|id| index_of.get(id).copied())
            .collect();
        callees.extend(indirect.iter().copied());
        unpriced_indirect += usize::from(!fault.unbounded.is_empty());
        graph.add_rec_node(frame.clone(), callees, p.depth);
    }
    ProgramGraph {
        graph,
        frames,
        unpriced_indirect,
    }
}

/// The **crash trail's capacity** for one compiled unit (`plan_call_stack.md`
/// §2.2, ruling #46 (2)): the maximum call DEPTH in frames over the subgraph
/// the unit's entry roots reach — the Ring capacity that retires
/// `Types.ck`'s magic `List<Frame, 64>`.
///
/// # The roots this seam can see today, and the ones it cannot
///
/// The roots are the plans the query already marks as program entries: `fn
/// main` and each `test fn` ([`EntryKind`]). **An actor's `receive` handlers
/// are NOT reachable from them**, and neither is any of the §2a lifecycle
/// (`ck_start` → `ck_arm` → `ck_wind` → `ck_beat` → `ck_serve` → `ck_turn` →
/// `ck_drain` → `ck_step` → the handler). Two independent reasons, both
/// structural:
///
/// 1. **The graph is app-only.** `sizes::app_module_files` plans the app's own
///    modules; the chain into `ck_start` is entered by the stdlib entry
///    shell's `Program::boot(…)` expansion (`ck_load::desugar::boot`), which is
///    not a node here. So no edge crosses into the lifecycle at all.
/// 2. **An actor page usually declares no entry.** `counter_inc`,
///    `receive_dispatch` and friends have no `fn main` and no `test fn`, so
///    the root set is EMPTY and the capacity is `0` frames — the honest answer
///    for "this unit's entry", and a useless one for an actor.
///
/// That is the same gap `plan`'s `main_id` comment records (DET-2 / ruling
/// #40): an actor's roots are `spawn` and each `receive`, and enumerating them
/// is Stage 4's `EntryKind` work, not this seam's. **The trail capacity for an
/// actor unit must later be folded over those roots** — one per `receive`
/// handler plus `spawn`, per seat — and until they exist, an actor unit's
/// number here is `0` and must not be wired to a Ring.
///
/// (The one edge that WOULD carry the lifecycle if the graph reached it is
/// already priced and needs nothing new: `ck_wind` passes `ck_beat` to
/// `Floor::tick`, and `recursion::callee_fn_ids` reads call edges off name
/// RESOLUTION, so a function named as an argument is an edge exactly as a
/// function called is. `ck_codegen::tick` turns the row back into a direct
/// call through a static compare chain — no `FuncAddr`, no `CallIndirect` —
/// so nothing about the drive is an invisible edge.)
pub(super) fn trail_capacity(files: &[FilePlan<'_>], program: &ProgramGraph) -> TrailCapacity {
    let plans: Vec<&FnPlan> = files.iter().flat_map(|f| f.fns.iter()).collect();
    let roots: Vec<usize> = plans
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.entry.is_some().then_some(i))
        .collect();
    let mut seen = vec![false; plans.len()];
    let mut stack: Vec<usize> = roots.clone();
    while let Some(n) = stack.pop() {
        if std::mem::replace(&mut seen[n], true) {
            continue;
        }
        stack.extend(program.graph.nodes[n].callees.iter().copied());
    }
    TrailCapacity {
        depth: trail_depth(&program.graph, &roots),
        roots: roots.iter().map(|&i| plans[i].label.clone()).collect(),
        reachable: seen
            .iter()
            .enumerate()
            .filter(|&(_, r)| *r)
            .map(|(i, _)| plans[i].label.clone())
            .collect(),
        unpriced_indirect: program.unpriced_indirect,
    }
}

/// One compiled unit's crash-trail capacity — the number the next sub-slice
/// sizes `Ring<Frame, …>` with, and the evidence for what it covers.
pub struct TrailCapacity {
    /// The depth in **FRAMES** (`ck_types::trail_depth`: a `TypeSize` whose
    /// `bounded_bytes` counts activation records, not bytes), or the components
    /// that defeated it.
    pub depth: TypeSize,
    /// The entry roots it was folded over, as the report labels them. Empty for
    /// a unit that declares no entry — see [`trail_capacity`]'s note on actors.
    pub roots: Vec<String>,
    /// Every planned fn reachable from those roots, as the report labels them:
    /// which functions the capacity actually covers, stated rather than
    /// assumed.
    pub reachable: Vec<String>,
    /// Planned fns holding an indirect-call site the producer did not
    /// enumerate. **Must be `0`**: ruling #46 (2) refuses a capacity over a
    /// graph with invisible edges.
    pub unpriced_indirect: usize,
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
    if p.template {
        node.push(Node::new(kind::NOTE, TEMPLATE_NOTE));
    }
    unbounded_children(&stack.unbounded, &mut node);
    node
}

/// What a bound template's own row says: its caller supplies the bound, so the
/// row is the template, and each call is priced on a stamp's row.
const TEMPLATE_NOTE: &str = "a template stamped per call: each stamp is priced on its own row";
