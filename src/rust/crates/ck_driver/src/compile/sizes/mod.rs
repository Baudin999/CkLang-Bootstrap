//! `ckc sizes` — the **whole-app size query**, query #1 of the compiler's
//! host-tooling read surface ([`crate::query`]).
//!
//! No codegen and no container: it loads the app closure, refuses to answer
//! unless the closure **type-checks** ([`crate::query::clean_closure`] then
//! `super::typecheck`), lowers each body to Floor IR to see what it allocates,
//! and folds the **existing** sizing laws over every declaration. It adds
//! **zero** new sizing laws — `ck_types::arena_size` and `ck_lower::arena`
//! already own them:
//!
//! | declaration | the law folded over it |
//! |-------------|------------------------|
//! | `record`    | `type_size` — Σ of the fields |
//! | `actor`     | `arena_size` over the §2a record — state / call stack / mailbox |
//! | `data`      | `type_size` over the union — max(cases) + tag |
//! | `type` / `newtype` | `type_size` over the declared type |
//! | `fn` / `test fn`   | `frame_layout` over the body's slots **+** `ck_lower::arena`'s loop-scaled allocation walk (this activation), then `deepest_chain_rec` (the chain) — see [`fns`] |
//!
//! `--mem` sizes the entry actor alone ([`super::actor_arena_size`]); this
//! query is the same [`ck_types::arena_size`] fold over the same §2a record,
//! widened to every declaration, so the two report the same regions for the
//! same actor (`tests/sizes_query.rs` pins that against `actor_state`'s known
//! `17 B bounded [state 17 B, call_stack 0 B, mailbox 0 B]`).
//!
//! # Honesty is preserved end to end
//!
//! A type with no static bound is **never** given a number. `ck_types` reports
//! it as an [`ck_types::UnboundedComponent`] carrying a path, a type label, and
//! a reason; this query surfaces each one as its own child node and marks the
//! parent's value `"… B + unbounded"`. Nothing here invents, rounds, or
//! defaults a byte count.
//!
//! The same rule applies to what was *measured*, not just to what was bounded.
//! A `fn`'s value names its own composition
//! (`"80 B (frame slots + body allocations)"`), and where a term could not be
//! priced — a body the pass refused, an allocation site the checker left
//! untyped — it is reported as an unbounded component rather than defaulted to
//! zero. See [`fns`].
//!
//! And to a **position**: on a page that declared an `actor`, every span is the
//! §2a expansion's, not the author's line, so the page says so
//! ([`DESUGARED_POSITIONS`]) rather than let a reader trust a click-to-jump
//! that lands somewhere else.
//!
//! # Determinism
//!
//! Identical input ⇒ byte-identical output. Files are sorted by display path,
//! declarations keep source order, and the one hash map in reach
//! (`fn_decls_by_id`'s shape) is never iterated — every lookup is keyed.

use std::path::Path;

use ck_hir::Interner;
use ck_load::{LoadedFile, LoadedKind, LoadedProject};
use ck_resolve::resolve_module_bodies;
use ck_types::{
    InternerLayout, ParsedModule, TypeSize, UnboundedComponent, build_field_types,
    build_payload_types,
};

use crate::query::{Node, Span, kind};

use super::{ClosureAnalysis, CompileError, Tables, analyze_closure};

mod allocs;
mod decls;
pub use decls::NOT_COMPOSED;
mod fns;
pub use fns::TrailCapacity;
mod program;
mod stamps;

#[cfg(test)]
mod tests;

/// The `generator` field of every `ckc sizes` JSON envelope.
pub const GENERATOR: &str = "ckc sizes";

/// Size every declaration in the app rooted at `app_root` (with `stdlib_root`
/// injected so cross-module refs bind) and return the report tree.
///
/// The tree nests `project → file → declaration → breakdown`. It is
/// presentation-free: [`crate::query::to_text`] and [`crate::query::to_json`]
/// render it, and a caller that wants neither can walk it.
///
/// # Errors
/// [`CompileError::FrontEnd`] if the closure raised any front-end diagnostic —
/// a query answers about a program the compiler understands, or it answers with
/// the diagnostics. It never emits a partial tree.
pub fn app_sizes(app_root: &Path, stdlib_root: &Path) -> Result<Node, CompileError> {
    app_sizes_and_faults(app_root, stdlib_root).map(|out| out.tree)
}

/// Every entry point whose composed footprint the compiler cannot bound — the
/// E0760 door's input ([`fns::FootprintFault`]).
///
/// Shares [`app_sizes`]'s single pass rather than repeating it, so the refusal
/// and the tree that explains it can never disagree about the same program.
///
/// # Errors
/// As [`app_sizes`]: the closure's own front-end diagnostics.
pub fn app_footprint_faults(
    app_root: &Path,
    stdlib_root: &Path,
) -> Result<Vec<fns::FootprintFault>, CompileError> {
    app_sizes_and_faults(app_root, stdlib_root).map(|out| out.faults)
}

/// The **crash trail's Ring capacity** for the app compiled as one unit
/// (`plan_call_stack.md` §2.2, ruling #46 (2)): the maximum call depth in
/// FRAMES over the subgraph its entry roots reach, folded over the same
/// closure-wide call graph `ckc sizes` prices the bytes with — *"the stack's
/// size and the trace's capacity are the same number, computed once."*
///
/// The roots are whatever the plans mark as entries, which under `ckc test`
/// is every `test fn` and on the run path is `fn main`. Read
/// [`fns::trail_capacity`] before wiring this to anything: an actor unit's
/// roots do not exist yet, and its capacity is `0` until they do.
///
/// # Errors
/// As [`app_sizes`]: the closure's own front-end diagnostics.
pub fn app_trail_capacity(
    app_root: &Path,
    stdlib_root: &Path,
) -> Result<fns::TrailCapacity, CompileError> {
    app_sizes_and_faults(app_root, stdlib_root).map(|out| out.trail)
}

/// What the one sizing pass produces: the report tree, the E0760 door's faults,
/// and the unit's crash-trail capacity — all off the same plans and the same
/// closure-wide call graph, so no two of them can disagree about one program.
struct SizesOutcome {
    /// The `project → file → declaration → breakdown` report tree.
    tree: Node,
    /// Every entry point whose composed footprint carries an unbounded
    /// component.
    faults: Vec<fns::FootprintFault>,
    /// The unit's maximum call depth in frames.
    trail: fns::TrailCapacity,
}

/// The one pass: the report tree, the door's faults and the trail capacity, off
/// the same plans and the same closure-wide call graph.
fn app_sizes_and_faults(app_root: &Path, stdlib_root: &Path) -> Result<SizesOutcome, CompileError> {
    let loaded = crate::query::clean_closure(app_root, stdlib_root)?;
    loaded_sizes(&loaded, app_root)
}

/// The **crash trail's `Ring` capacity** for a closure the caller has already
/// loaded — the emit path's reader of the one fold `ckc sizes` reads
/// (`plan_call_stack.md` §2.2, ruling #46 (2)).
///
/// The emit path needs the number BEFORE lowering (it sizes the raise cell and
/// bounds every append), and it holds the closure already, so it enters here
/// rather than through [`app_trail_capacity`]'s second load. **One law, two
/// callers** — never a second graph: a capacity folded by different arithmetic
/// than the one `ckc sizes` reports would be exactly the disagreement the
/// single-pass shape exists to prevent.
///
/// `0` — an honest empty trail, every append compiled away — whenever the
/// number is not proven:
///
/// - the closure does not size (the query's own front-end refusal),
/// - the reachable chain carries an unbounded component (the E0760 carriers),
/// - a planned body holds an indirect-call site the producer did not enumerate
///   (ruling #46 (2) refuses a capacity over a graph with invisible edges),
/// - **an ACTOR unit**, whose `receive` handlers are not reachable from any
///   root the app-only graph has (see [`fns::trail_capacity`]). Their roots are
///   `spawn` and each `receive`, per seat, and enumerating them is
///   `plan_call_stack` Stage 4's `EntryKind` work. Until then `0` is the honest
///   answer and NOT a Ring capacity — which is what this seam returns, because
///   an actor page declares no entry and the fold reports depth `0`.
pub(in crate::compile) fn loaded_trail_capacity(loaded: &LoadedProject, app_root: &Path) -> u32 {
    let Ok(out) = loaded_sizes(loaded, app_root) else {
        return 0;
    };
    if !out.trail.depth.unbounded.is_empty() || out.trail.unpriced_indirect != 0 {
        return 0;
    }
    u32::try_from(out.trail.depth.bounded_bytes).unwrap_or(0)
}

/// The one pass over an **already-loaded** closure — see [`app_sizes_and_faults`].
fn loaded_sizes(loaded: &LoadedProject, app_root: &Path) -> Result<SizesOutcome, CompileError> {
    let mut interner = Interner::new();
    // The size query emits no object, so the backend level is inert — the
    // validated default keeps it out of the query's signature (as `--mem` does).
    let analysis = analyze_closure(loaded, &mut interner, ck_codegen::BackendOpt::default());

    // The type-layout facts the size walk reads, built over the WHOLE closure:
    // an app record's field may name a stdlib record, so a per-file table would
    // read that field `Unknown` and report it unbounded for the wrong reason.
    let pages: Vec<ParsedModule<'_>> = closure_pages(loaded, &analysis, &mut interner);
    let field_types = build_field_types(
        pages.iter().copied(),
        &analysis.linked.modules,
        &mut interner,
    );
    let payload_types = build_payload_types(
        pages.iter().copied(),
        &analysis.linked.modules,
        &mut interner,
    );

    // The project-global type-check cascade. A `fn`'s frame is the slots its
    // body binds, and those types exist only here — so this query now answers
    // about a program that TYPE-CHECKS, not merely one that resolves.
    let tables = super::typecheck::typecheck_app_closure(
        loaded,
        app_root,
        None,
        &analysis.linked,
        &analysis.effects,
        super::typecheck::Surface::Run,
        &mut interner,
    )?;

    // Phase A — everything that needs to intern (name lookups, body resolution,
    // body checking, lowering) happens first and reduces each declaration to
    // owned `Ty`s / Floor IR, because the layout below takes the interner
    // immutably.
    let inputs = allocs::LowerInputs::new(&analysis, &tables, &mut interner);
    let mut stamps = stamps::Stamps::new(&tables, &analysis.intrinsics);
    let mut plans: Vec<FilePlan<'_>> = app_module_files(loaded, app_root)
        .filter_map(|f| {
            // The entry fn, when this page declares it (`LoadedProject::entry`).
            let entry = loaded
                .entry
                .as_ref()
                .filter(|(m, _)| f.module_name() == Some(m));
            let ctx = (&inputs, &tables, &mut stamps);
            plan_file(
                f,
                entry.map(|(_, func)| func.as_str()),
                &analysis,
                ctx,
                &mut interner,
            )
        })
        .collect();
    plan_all_stamps(
        loaded,
        app_root,
        &analysis,
        (&inputs, &tables, &mut stamps),
        &mut plans,
        &mut interner,
    );
    plans.sort_by(|a, b| a.path.cmp(&b.path));
    let list_id = super::sizing::list_type_id(&interner);

    // Phase B — one layout, one fold, one tree. The call graph spans the WHOLE
    // closure (`fns::program_graph`): a deepest chain that stopped at the file
    // boundary reported a bounded number for a program it had not finished
    // walking.
    let layout = InternerLayout::new(&interner, &field_types, &payload_types, list_id);
    let program = fns::program_graph(&plans, &inputs, &layout, &fns::indirect_targets(&plans));
    let mut root = Node::new(kind::PROJECT, project_label(app_root));
    let mut base = 0;
    for plan in &plans {
        root.push(render_file(plan, base, &program, &layout, &interner));
        base += plan.fns.len();
    }
    // The program-level terms come last and are NOT any file's and NOT any
    // actor's: what the actors cost is above, what the drive costs is here.
    if let Some(node) = program::plex_node(&tables.plex) {
        root.push(node);
    }
    if let Some(node) = program::node(plans.iter().any(|p| p.registers_tick)) {
        root.push(node);
    }
    Ok(SizesOutcome {
        faults: fns::entry_faults(&plans, &program),
        trail: fns::trail_capacity(&plans, &program),
        tree: root,
    })
}

/// The root node's label. `display_path` renders a path beneath the cwd
/// *relative* to it, which makes the cwd itself the empty string — a blank
/// heading for the common `ckc sizes .`. Fall back to the resolved path then.
fn project_label(app_root: &Path) -> String {
    let relative = crate::load::display_path(app_root);
    if relative.is_empty() {
        app_root.display().to_string()
    } else {
        relative
    }
}

/// Every closure module file as a [`ParsedModule`] page — the layout tables'
/// input. A file whose module name does not link is skipped (it contributed no
/// scope either).
///
/// `pub(in crate::compile)` because every query that builds a
/// [`ck_types::TypeLayout`] needs the SAME closure-wide input: the recursion
/// query sizes parameters whose types (and whose `newtype` representations —
/// `Types.ck`'s `List` / `String` descriptors) are declared in the stdlib, not
/// in the app page being analyzed. One page's table reads those `Unknown`.
pub(in crate::compile) fn closure_pages<'a>(
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Vec<ParsedModule<'a>> {
    loaded
        .module_files()
        .filter_map(|f| {
            let module = analysis
                .linked
                .modules
                .module(interner.intern(f.module_name()?))?;
            Some(ParsedModule {
                tree: &f.tree,
                src: &f.src,
                module,
            })
        })
        .collect()
}

/// The app's own implementation modules — the files this query reports on. The
/// injected stdlib is closure context, not the subject; a `.ckh` header
/// publishes signatures but declares no bodies, so it is skipped for the same
/// reason the recursion query skips it.
fn app_module_files<'a>(
    loaded: &'a LoadedProject,
    app_root: &'a Path,
) -> impl Iterator<Item = &'a LoadedFile> {
    loaded.module_files().filter(move |f| {
        f.path.starts_with(app_root) && matches!(f.kind, LoadedKind::Module { is_header: false })
    })
}

/// One app file reduced to interner-free plans, ready for the phase-B fold.
struct FilePlan<'a> {
    /// The file as the diagnostics render it — also the sort key, so the report
    /// is ordered independently of the loader's walk.
    path: String,
    /// The page source the plans' spans index into. **The loaded source**: for
    /// a page that declared an `actor`, that is the §2a desugar's output, which
    /// is what every later stage (and every diagnostic) already reports against.
    src: &'a str,
    /// Whether this page declared an `actor`, i.e. whether [`src`](Self::src)
    /// is the §2a expansion rather than the bytes the author typed — which is
    /// what makes every span on it the expansion's position. See
    /// [`DESUGARED_POSITIONS`].
    desugared: bool,
    /// Whether any body on this page registers the recurring tick — the fact
    /// that makes the program declare the program-wide timer table
    /// ([`program`]). A page-level observation folded to a program-level term,
    /// because the table is one cell for the whole program.
    registers_tick: bool,
    decls: Vec<decls::DeclPlan>,
    fns: Vec<fns::FnPlan>,
}

/// Reduce one app file to its declaration and function plans. `None` when the
/// file's module did not link (it has no scope to resolve names against).
fn plan_file<'a>(
    f: &'a LoadedFile,
    entry: Option<&str>,
    analysis: &ClosureAnalysis,
    ctx: (&allocs::LowerInputs, &Tables, &mut stamps::Stamps),
    interner: &mut Interner,
) -> Option<FilePlan<'a>> {
    let (inputs, tables, stamps) = ctx;
    let module_id = f
        .module_name()
        .and_then(|m| analysis.linked.modules.module(interner.intern(m)))?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let resolved = resolve_module_bodies(
        &f.tree,
        &f.src,
        scope,
        &analysis.linked.modules,
        &analysis.effects,
        interner,
    );
    let facts = allocs::FileFacts::new(&resolved, analysis, tables, interner);
    Some(FilePlan {
        path: crate::load::display_path(&f.path),
        src: &f.src,
        desugared: !f.expansions.blocks.is_empty(),
        registers_tick: program::registers_tick(&resolved, &analysis.intrinsics),
        decls: decls::plan(f, scope, interner, &tables.seat_consts),
        fns: fns::plan(
            (f, entry),
            scope,
            &resolved,
            (inputs, &facts, tables),
            stamps,
            interner,
        ),
    })
}

/// Plan every bound stamp the planned bodies call ([`stamps`]), appending each
/// to the file that declares its template, until no body mints a new one. The
/// walk terminates because each template stamps at most `MAX_STAMPS_PER_TEMPLATE`
/// copies; a stamp whose template is not an app module's is left unplanned,
/// exactly as a call into the stdlib always was.
fn plan_all_stamps(
    loaded: &LoadedProject,
    app_root: &Path,
    analysis: &ClosureAnalysis,
    ctx: (&allocs::LowerInputs, &Tables, &mut stamps::Stamps),
    plans: &mut [FilePlan<'_>],
    interner: &mut Interner,
) {
    let (inputs, tables, stamps) = ctx;
    loop {
        let pending = stamps.take_pending();
        if pending.is_empty() {
            return;
        }
        for f in app_module_files(loaded, app_root) {
            let path = crate::load::display_path(&f.path);
            let Some(plan) = plans.iter_mut().find(|p| p.path == path) else {
                continue;
            };
            let Some(scope) = f
                .module_name()
                .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
                .and_then(|m| analysis.linked.modules.scope(m))
            else {
                continue;
            };
            let resolved = resolve_module_bodies(
                &f.tree,
                &f.src,
                scope,
                &analysis.linked.modules,
                &analysis.effects,
                interner,
            );
            let facts = allocs::FileFacts::new(&resolved, analysis, tables, interner);
            let ctx = (inputs, &facts, tables);
            let planned = fns::plan_stamps(f, scope, &resolved, ctx, (&pending, stamps), interner);
            plan.fns.extend(planned);
        }
    }
}

/// What an actor-declaring page's positions actually point at.
///
/// The §2a desugar is source-to-source and re-parses, so every span on such a
/// page indexes the *regenerated* text: in `actor_state`, the author's `fn add`
/// on line 26 reports as line 37. This is compiler-wide, not a defect of this
/// query — the same page's E0301 renders at the expansion's line too — and the
/// fix is a desugar source map, a slice of its own
/// (`plan_actor_state.md` §2a · "Known limitation").
///
/// So the query states it. A click-to-jump that silently lands eleven lines off
/// is worse than one that warns it will: the reader can hold the number and
/// distrust the position, which is exactly the true state of affairs.
const DESUGARED_POSITIONS: &str = "note: this page declares an `actor`, so the positions below are the \
     desugar's, not the lines you wrote";

/// One file's node: the desugar caveat when it applies, then its declarations
/// in source order, then its functions.
fn render_file(
    plan: &FilePlan<'_>,
    base: usize,
    program: &fns::ProgramGraph,
    layout: &InternerLayout<'_>,
    interner: &Interner,
) -> Node {
    let mut node = Node::new(kind::FILE, plan.path.clone());
    if plan.desugared {
        node.push(Node::new(kind::NOTE, DESUGARED_POSITIONS));
    }
    for decl in &plan.decls {
        node.push(decls::render(decl, plan, layout, interner));
    }
    for fn_node in fns::render_all(plan, base, program) {
        node.push(fn_node);
    }
    node
}

// -- shared value formatting --------------------------------------------------

/// A [`TypeSize`] as a node value: the bounded byte total, plus an explicit
/// `+ unbounded` marker when the compiler refused to bound part of it. **Never**
/// a guessed total — the unbounded components are listed as their own nodes.
fn size_value(size: &TypeSize) -> String {
    if size.is_bounded() {
        format!("{} B", size.bounded_bytes)
    } else {
        format!("{} B + unbounded", size.bounded_bytes)
    }
}

/// A plain byte count as a node value.
fn bytes_value(bytes: u64) -> String {
    format!("{bytes} B")
}

/// One node per unbounded component, naming the path that reaches it, its type
/// label, and why it has no static size. Appended to whichever declaration the
/// component was reported under, where the path is rooted.
fn unbounded_children(components: &[UnboundedComponent], into: &mut Node) {
    for c in components {
        let path = if c.path.is_empty() {
            "<root>"
        } else {
            c.path.as_str()
        };
        into.push(Node::new(
            kind::UNBOUNDED,
            format!(
                "{path}: {} — {}",
                c.ty,
                crate::progress::reason_label(c.reason)
            ),
        ));
    }
}

/// The query-surface position of `span` within `plan`'s page.
fn span_in(plan: &FilePlan<'_>, span: ck_span::Span) -> Span {
    Span::at(&plan.path, plan.src, span)
}
