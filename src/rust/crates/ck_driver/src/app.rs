//! The non-interactive "load a file, spawn an actor, observe" path.
//!
//! Used by the corpus integration tests (`crates/ck_driver/tests/corpus.rs`)
//! and the REPL's `spawn` / `run` commands, which share the same lookup
//! helpers so a corpus assertion exercises exactly the path the user gets at
//! `ck --interactive`. Order-2 (R1) added `run_test_fn`: a top-level
//! `test fn` is evaluated as the spawned actor's behavior; the recorded meta
//! events include the test-lifecycle + every `AssertEvaluated` per
//! `docs/impl/runtime/R1-executor-core.md`. Actor-decl spawn (`Runtime::spawn`
//! with a trivial closure) is still order-1.

use std::path::Path;

use ck_diag::Diagnostic;
use ck_hir::{FnKind, ItemRef};
use ck_resolve::lower_body;
use ck_rt::{ActorId, MetaEvent, Runtime};
use ck_syntax::{DeclHead, SyntaxNode, child_nodes};

use std::path::PathBuf;

use crate::load::{FrontEnd, LoadedProgram, front_end, load_program};

/// What looking `name` up in a loaded module told us.
pub(crate) enum ActorLookup {
    /// The name is bound, and it names an `actor` declaration.
    Actor,
    /// The name is bound, but to something other than an actor (a `fn`, `type`,
    /// `const`, `module`). The kind word is carried so the error can name it.
    WrongKind(&'static str),
    /// The name is not bound in this module.
    Unknown,
}

/// Resolve `name` against `program`'s top-level symbol table.
pub(crate) fn lookup_actor(program: &mut LoadedProgram, name: &str) -> ActorLookup {
    let sym = program.interner.intern(name);
    let scope = program
        .modules
        .scope(program.module_id)
        .expect("loaded program must have its module's scope in the table");
    match scope.lookup(sym) {
        None => ActorLookup::Unknown,
        Some(entry) => match entry.item {
            ItemRef::Actor(_) => ActorLookup::Actor,
            other => ActorLookup::WrongKind(other.kind_str()),
        },
    }
}

/// Outcome of looking up + running a `test fn` by name.
pub(crate) enum TestLookup {
    /// The lookup succeeded and the test ran. `actor` is the spawned child's
    /// id; `events` is *only the events emitted during the run* (not the
    /// whole meta stream), in emission order.
    Ran {
        actor: ActorId,
        events: Vec<MetaEvent>,
    },
    /// The name is bound, but to something other than a `test fn` (a regular
    /// `fn`, a `type`, …). The kind word is carried so the error can name it.
    NotATest(&'static str),
    /// The name is not bound in this module.
    Unknown,
}

/// Look up the top-level `test fn` `name` in `program` and run its body as
/// the behavior of a freshly-spawned actor on `runtime`. The actor's lifecycle,
/// every `AssertEvaluated`, and the `TestPassed` / `TestFailed` event land on
/// `runtime.meta()` in order. Returns the spawned actor's id and the slice of
/// events that fired during the run (so the caller can show / assert against
/// the runtime-relevant subset without re-scanning).
pub(crate) fn run_test_fn(
    program: &mut LoadedProgram,
    name: &str,
    runtime: &mut Runtime,
) -> TestLookup {
    let sym = program.interner.intern(name);
    let scope = program
        .modules
        .scope(program.module_id)
        .expect("loaded program must have its module's scope in the table");
    let Some(entry) = scope.lookup(sym) else {
        return TestLookup::Unknown;
    };
    let fn_id = match entry.item {
        ItemRef::Fn(id) => id,
        other => return TestLookup::NotATest(other.kind_str()),
    };
    // The flat namespace makes an `Fn` collide with an `Actor` at N5 / E0304;
    // here the resolver-allocated `FnData` carries `FnKind::Test` only for a
    // declared `test fn`. A regular `fn` is reported as such to keep the
    // error message specific.
    let data = program.interner.fn_data(fn_id);
    if !matches!(data.kind, FnKind::Test) {
        return TestLookup::NotATest("function");
    }
    // Should not happen — every top-level fn lands in the map — but staying
    // total beats a panic on a load that produced no body (malformed source
    // the parser already diagnosed).
    let Some(&body_index) = program.resolved.bodies_by_fn.get(&fn_id) else {
        return TestLookup::Unknown;
    };
    let Some(body_node) = find_fn_body_node(&program.tree, &program.src, name) else {
        return TestLookup::Unknown;
    };
    let lowered = lower_body(
        body_node,
        &program.resolved.bodies[body_index],
        &program.src,
        &mut program.interner,
    );

    // Move the per-spawn evaluation context into the boxed `Behavior`. The
    // `Interner` doesn't impl `Clone`, so we hand the boxed closure a fresh
    // owned `Interner` populated with just the names the evaluator might
    // look up; today the evaluator doesn't actually read names through the
    // interner (it recognizes assert ops by `OpId`), so any interner suffices
    // for v0. We re-borrow the loaded one here through an `Arc<Mutex<…>>` so
    // a future widening can read names without a clone.
    let src = program.src.clone();
    let builtin = program.builtin_assert;
    let test_name = name.to_owned();
    let interner_holder = ck_hir::Interner::new();
    let before = runtime.meta().events().len();
    let actor = runtime.spawn(
        name,
        Box::new(move |ctx| {
            let _ =
                ck_eval::run_test_body(ctx, &lowered, &interner_holder, &src, builtin, &test_name);
        }),
    );
    let events = runtime.meta().events()[before..].to_vec();
    TestLookup::Ran { actor, events }
}

/// Walk `tree` (a parse tree root) for a top-level `fn` / `test fn` whose name
/// text matches `name`, and return the body block node (the input to
/// `lower_body`). Used to bridge the symbol-table lookup (returns a `FnId`)
/// back to the AST node lowering needs. The AST is small; a linear scan is
/// fine for v0.
fn find_fn_body_node<'a>(tree: &'a SyntaxNode, src: &str, name: &str) -> Option<&'a SyntaxNode> {
    for node in child_nodes(tree) {
        // Skip non-decl children (the `ModuleHeader` at the top of every file,
        // trivia nodes, error nodes). The earlier version used `?` here which
        // *returned* on the first non-decl child — bug, not laziness.
        let Some(head) = DeclHead::from_node(node) else {
            continue;
        };
        match head {
            DeclHead::Fn(f) => {
                if f.name().is_some_and(|t| t.text(src) == name) {
                    return f.body();
                }
            }
            DeclHead::Test(t) => {
                if let Some(inner) = t.inner_fn()
                    && inner.name().is_some_and(|t| t.text(src) == name)
                {
                    return inner.body();
                }
            }
            _ => {}
        }
    }
    None
}

/// Load `path`, resolve `actor` against its top-level decls, boot a fresh
/// runtime, spawn it, and return the recorded meta events. The lookup is the
/// same one the REPL uses, so a passing corpus test is also a green REPL.
///
/// # Errors
/// Returns a rendered diagnostic string if the file fails to load (lex / parse
/// / collect diagnostics fire), or a plain-language error if `actor` does not
/// name an actor decl in the loaded module.
pub fn run_actor(path: &Path, actor: &str) -> Result<Vec<MetaEvent>, String> {
    let mut program = load_program(path)?;
    match lookup_actor(&mut program, actor) {
        ActorLookup::Actor => {
            let mut runtime = Runtime::boot();
            runtime.spawn(actor, Box::new(|_ctx| {}));
            Ok(runtime.meta().events().to_vec())
        }
        ActorLookup::Unknown => Err(format!(
            "no actor named `{actor}` in module `{}`",
            program.module_name
        )),
        ActorLookup::WrongKind(kind) => Err(format!(
            "`{actor}` is a {kind}, not an actor (module `{}`)",
            program.module_name
        )),
    }
}

/// The structured front-end diagnostics for `path`, paired with the source
/// text their spans index into — for callers that *reconcile* diagnostics
/// rather than render them (the corpus `trap.md` harness in `tests/corpus.rs`).
/// A file that loads clean yields an empty diagnostic vec.
///
/// # Errors
/// Returns a rendered message for the non-diagnostic failures (unreadable file,
/// no module declaration) — failures with no span to reconcile.
pub fn load_diagnostics(path: &Path) -> Result<(String, Vec<Diagnostic>), String> {
    match front_end(path)? {
        FrontEnd::Loaded(program) => Ok((program.src, Vec::new())),
        FrontEnd::Diagnostics {
            src, diagnostics, ..
        } => Ok((src, diagnostics)),
    }
}

/// The per-file front-end diagnostics for the project closure rooted at
/// `app_root`, with `stdlib_root` injected as the always-present unit. Each
/// returned triple is `(source path, that file's text, its diagnostics)` for one
/// **app-owned** module file; the injected stdlib's own files are linked (so the
/// app's cross-module refs resolve) but reconcile against *their* `trap.md`, not
/// this app's. The closure sibling of [`load_diagnostics`], used by the corpus
/// `trap.md` harness so floor refs and `.ckh`/`.ck` header pairs resolve.
///
/// A file with no diagnostics is omitted; the harness treats "absent" as "clean".
#[must_use]
pub fn closure_diagnostics(
    app_root: &Path,
    stdlib_root: &Path,
) -> Vec<(PathBuf, String, Vec<Diagnostic>)> {
    crate::load::closure_diagnostics(app_root, stdlib_root)
        .into_iter()
        .map(|f| (f.path, f.src, f.diagnostics))
        .collect()
}

/// Load `path`, find the top-level `test fn` named `name`, run its body as
/// the behavior of a spawned actor on a fresh runtime, and return the events
/// that fired during the run. This is the order-2 (R1) sibling of
/// [`run_actor`] — same load path, but the spawned actor's behavior is the
/// evaluated test rather than a no-op.
///
/// # Errors
/// Returns a rendered diagnostic string if the file fails to load, or a
/// plain-language error if `name` is unknown or names a non-`test fn`.
pub fn run_test(path: &Path, name: &str) -> Result<Vec<MetaEvent>, String> {
    let mut program = load_program(path)?;
    let mut runtime = Runtime::boot();
    match run_test_fn(&mut program, name, &mut runtime) {
        TestLookup::Ran { events, .. } => Ok(events),
        TestLookup::Unknown => Err(format!(
            "no test fn named `{name}` in module `{}`",
            program.module_name,
        )),
        TestLookup::NotATest(kind) => Err(format!(
            "`{name}` is a {kind}, not a `test fn` (module `{}`)",
            program.module_name,
        )),
    }
}
