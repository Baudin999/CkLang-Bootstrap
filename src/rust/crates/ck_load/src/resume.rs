//! Resuming a closure walk into a second unit, reusing an earlier load.
//!
//! `ckc check` / `ckc run` build the exotic-literal matcher harness from the
//! stdlib before they can lex the app (the matcher must exist first). Both
//! passes need the same stdlib files; [`load_project_resumed`] lets the second
//! pass continue the first one's walk instead of re-reading, re-lexing and
//! re-parsing every stdlib file.

use std::path::Path;

use ck_lex::LiteralMatcher;

use crate::FileSystem;
use crate::loader::{Ctx, LoadedProject, finish, load_unit, normalize};
use crate::program::{read_roster, read_test_roster};

/// Resume a closure walk into `root`, reusing every file `prior` already read,
/// lexed and parsed. `prior` must have been produced by a load of the injected
/// stdlib (or any unit set that is a prefix of this closure); the units it
/// already visited are skipped, so only the app's own files are ingested — the
/// stdlib is never re-read.
///
/// [`FileId`]s continue from `prior`'s (files are appended), which preserves the
/// loader's "stdlib first, app after" ordering — the same file order a single
/// [`load_project_with_matcher`] over the whole closure produces.
///
/// `matcher` applies to files under `root` only, exactly as in
/// [`load_project_with_matcher`]. **A file `prior` already ingested keeps the
/// lexing it was ingested with**: resuming is only equivalent to a fresh
/// matcher-aware load when `root` shares no unit with `prior` — the caller must
/// fall back to a fresh load when the app root *is* the stdlib root.
///
/// `test_stdlib` is `Some(<stdlib root>)` when the closure is being loaded to
/// build a **test binary**, and it names where the run's OWN instance manifest
/// lives (the stdlib's `project.ck`, owner rulings #41/#43 — a test binary is a
/// program, and the actors its run needs are declared like every program's).
/// `None` on every other path, which is what keeps a non-test binary
/// byte-identical to one built before the test boot existed.
#[must_use]
pub fn load_project_resumed(
    fs: &dyn FileSystem,
    prior: LoadedProject,
    root: &Path,
    matcher: Option<&dyn LiteralMatcher>,
    test_stdlib: Option<&Path>,
) -> LoadedProject {
    let mut ctx = Ctx {
        files: prior.files,
        diagnostics: prior.diagnostics,
        visited: prior.visited,
        matcher,
        app_root: Some(normalize(root)),
        // `root` IS the entry here (the app, resumed after a cached stdlib),
        // so its own manifest supplies the setting — read by `load_unit`
        // before it discovers a single module.
        tick_ns: None,
        // Read below, once `root` is normalized — and then applied BACKWARD
        // over `prior`'s files, which were ingested when no roster existed.
        roster: crate::program::Roster::default(),
        tests: false,
    };
    let root = normalize(root);
    // The run's own instances first (roster position 1 onward), then the app's:
    // the aggregator a `test fn` asserts into must be live before any app
    // instance can start asserting.
    if let Some(stdlib) = test_stdlib {
        read_test_roster(fs, &normalize(stdlib), &mut ctx);
    }
    read_roster(fs, &root, &mut ctx, crate::LoadedKind::Project);
    load_unit(fs, &root, &mut ctx, true);
    finish(ctx)
}
