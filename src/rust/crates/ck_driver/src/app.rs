//! The front-end diagnostic surface the CLI and the corpus harness share.
//!
//! The `ckc check` CLI reuses [`load_diagnostics`] from here to render a single
//! file's front-end output; the corpus `trap.md` harness consumes
//! [`closure_diagnostics`]. (The pre-FS8 in-process actor-spawn model —
//! `run_actor` over `ck_rt`'s in-memory `Runtime` — died with the `ck_rt`
//! crate: everything that *runs* is a compiled CkLang binary in the container,
//! observed through the meta stream.)

use std::path::Path;
use std::path::PathBuf;

use ck_diag::Diagnostic;

use crate::load::{FrontEnd, front_end};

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
    closure_files(crate::load::closure_diagnostics(app_root, stdlib_root)).1
}

/// Split a [`crate::load::CheckedClosure`] into its app-file count and the
/// per-file `(path, src, diagnostics)` triples this module's callers consume.
fn closure_files(
    closure: crate::load::CheckedClosure,
) -> (usize, Vec<(PathBuf, String, Vec<Diagnostic>)>) {
    (
        closure.app_file_count,
        closure
            .diagnostics
            .into_iter()
            .map(|f| (f.path, f.src, f.diagnostics))
            .collect(),
    )
}

/// The `ckc check` closure diagnostics: resolution **plus** the type checker
/// (F5a), so `ckc check <dir>` surfaces the SAME type errors `ckc run` would.
/// Distinct from [`closure_diagnostics`] (resolution-only), which the corpus
/// `trap.md` reconcile consumes; the type stage belongs to the check command,
/// not the reconcile's front-end-completeness contract.
///
/// A file with no diagnostics is omitted; "absent" reads as "clean".
#[must_use]
pub fn closure_check_diagnostics(
    app_root: &Path,
    stdlib_root: &Path,
) -> (usize, Vec<(PathBuf, String, Vec<Diagnostic>)>) {
    closure_files(crate::load::closure_check_diagnostics(
        app_root,
        stdlib_root,
    ))
}

/// [`closure_diagnostics`], paired with the app-owned file count off the same
/// load (the vacuous-green guard, debt #58).
#[must_use]
pub fn closure_diagnostics_counted(
    app_root: &Path,
    stdlib_root: &Path,
) -> (usize, Vec<(PathBuf, String, Vec<Diagnostic>)>) {
    closure_files(crate::load::closure_diagnostics(app_root, stdlib_root))
}
