//! Which files a closure load reads, and through which filesystem. Split from
//! `load.rs` for the R3 file-LoC cap when the build-time `init` program
//! (`crate::init`) needed to read one page through an overlay.

use std::path::Path;

use ck_lex::LiteralMatcher;
use ck_load::{DiskFs, FileSystem, LoadedProject, load_project, load_project_with_matcher};

/// How a closure load reads its files: whether the run's test manifest joins,
/// and the filesystem every app page is read through.
#[derive(Clone, Copy)]
pub(crate) struct Files<'a> {
    /// The closure builds a TEST binary; see [`super::closure_load_resumed`].
    pub(crate) tests: bool,
    /// The disk, or an overlay holding one page the disk does not (`init`).
    pub(crate) fs: &'a dyn FileSystem,
}

impl Files<'static> {
    /// The run path: the disk, no test manifest.
    pub(crate) const RUN: Self = Self {
        tests: false,
        fs: &DiskFs,
    };
    /// The test path: the disk, plus the run's own instance manifest.
    pub(crate) const TESTS: Self = Self {
        tests: true,
        fs: &DiskFs,
    };
}

/// Load the closure's files, **resuming** into `prior` when the caller already
/// read, lexed and parsed the injected stdlib for an earlier pass (the matcher
/// harness). Resuming appends only the app's own files, so the stdlib is read
/// and parsed ONCE per process instead of once per pass.
///
/// The resume is taken only when the app root is not itself the stdlib root: a
/// file `prior` already ingested keeps the lexing it was ingested with (the
/// harness lexes content-free), so `ckc check <stdlib>` — where the stdlib IS
/// the app whose exotic literals must lex to `TypedLit` — must take the fresh,
/// matcher-aware load instead.
pub(super) fn closure_files(
    files: Files<'_>,
    app_root: &Path,
    stdlib_root: &Path,
    matcher: Option<&dyn LiteralMatcher>,
    prior: Option<LoadedProject>,
) -> LoadedProject {
    let fs = files.fs;
    match prior {
        Some(prior) if app_root != stdlib_root => ck_load::load_project_resumed(
            fs,
            prior,
            app_root,
            matcher,
            files.tests.then_some(stdlib_root),
        ),
        _ => match matcher {
            Some(m) => load_project_with_matcher(fs, app_root, Some(stdlib_root), m),
            None => load_project(fs, app_root, Some(stdlib_root)),
        },
    }
}
