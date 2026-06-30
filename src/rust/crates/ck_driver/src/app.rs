//! The "load a file, spawn an actor, observe" path.
//!
//! Used by the corpus integration tests (`crates/ck_driver/tests/corpus.rs`) to
//! exercise the order-1 substrate: spawning an `actor` decl runs its lifecycle
//! (boot → spawn → clean despawn) with a trivial behavior. Evaluating an actor's
//! real body is deferred to the codegen path (lowering → Cranelift → object →
//! run): there is no in-process behavior interpreter, so a loaded body is
//! type-checked and lowered, never walked. The `ck check` CLI reuses
//! [`load_diagnostics`] from here to render a single file's front-end output.

use std::path::Path;
use std::path::PathBuf;

use ck_diag::Diagnostic;
use ck_hir::ItemRef;
use ck_rt::{MetaEvent, Runtime};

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
