//! Debt #58 — `ckc check <relative-path>` used to silently load an EMPTY
//! closure and report "0 errors" (a vacuous green): a directory argument
//! spelled with a `.`/`./` component normalizes differently than the loader's
//! own lexical `ck_load::normalize`, so the closure's `starts_with(app_root)`
//! file attribution matched nothing and every diagnostic was silently dropped.
//!
//! The fix resolves the CLI's positional path (and, for a directory, the
//! stdlib root) against the process cwd via `std::fs::canonicalize` before
//! either reaches a closure load — the same guard `run`/`test` already carried
//! (`run::run_project`/`run::run_tests`). This drives the actual `ckc` binary
//! (not the library functions directly) so the CLI argument-handling seam
//! itself is under test, not just the closure loader beneath it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

/// The `check_tyerr` fixture (`tests/fixtures/check_tyerr`): name-resolution
/// clean, but its `-> Int fn main` returns a `String` literal — a real E0722
/// type error `ckc check` surfaces (see `tests/check.rs`). Using a fixture with
/// an ACTUAL diagnostic is what makes this a meaningful regression proof: the
/// pre-fix bug's failure mode was reporting such a project "clean".
fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("check_tyerr")
}

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`
/// (`<repo>/src/rust/crates/ck_driver`). Mirrors the sibling test files.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn stdlib_root() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// Run the real `ckc` binary as `check <path_arg> --stdlib <stdlib>` from
/// `cwd`, capturing its exit code and rendered output.
fn run_check(cwd: &Path, path_arg: &str) -> Output {
    Command::new(ck_binary())
        .current_dir(cwd)
        .arg("check")
        .arg(path_arg)
        .arg("--stdlib")
        .arg(stdlib_root())
        .output()
        .expect("spawn the `ckc` binary")
}

/// (a) A directory argument spelled `./check_tyerr` (the pre-fix footgun: a
/// leading `.` component) surfaces the SAME E0722 diagnostic, with the SAME
/// non-zero exit, as the plain relative spelling and the fully-resolved
/// absolute path. Before the fix, `./check_tyerr` silently loaded zero
/// app-owned files and printed "is clean", exit 0 — the vacuous green this
/// test exists to kill.
#[test]
fn relative_and_absolute_paths_agree_on_the_same_diagnostics() {
    let fixture = fixture_dir();
    let fixture_parent = fixture
        .parent()
        .expect("fixture has a parent (tests/fixtures)");

    let plain_relative = run_check(fixture_parent, "check_tyerr");
    let dot_relative = run_check(fixture_parent, "./check_tyerr");
    let absolute = run_check(
        &repo_root(),
        fixture.to_str().expect("fixture path is valid UTF-8"),
    );

    for (label, out) in [
        ("plain relative (`check_tyerr`)", &plain_relative),
        ("dot-prefixed relative (`./check_tyerr`)", &dot_relative),
        ("absolute", &absolute),
    ] {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !out.status.success(),
            "{label}: an ill-typed project must exit non-zero, not report clean \
             (stdout: {stdout:?}, stderr: {stderr:?})"
        );
        assert!(
            stderr.contains("E0722"),
            "{label}: must surface the E0722 type error; stderr was {stderr:?}"
        );
        assert!(
            !stdout.contains("is clean"),
            "{label}: must not report a vacuous clean over a real diagnostic; \
             stdout was {stdout:?}"
        );
    }
}

/// (b) A path that does not exist is a hard error naming the offending
/// argument — never a silent empty-closure "clean" report. Exercised with both
/// a dot-prefixed relative spelling and an absolute spelling, since the fix
/// canonicalizes both the same way.
#[test]
fn a_nonexistent_path_is_a_hard_error_not_a_vacuous_clean() {
    let cwd = repo_root();

    let relative = run_check(&cwd, "./there-is-no-such-project-dir-58");
    assert!(
        !relative.status.success(),
        "a nonexistent relative path must fail, not report clean"
    );
    let relative_stderr = String::from_utf8_lossy(&relative.stderr);
    assert!(
        relative_stderr.contains("there-is-no-such-project-dir-58"),
        "the error names the offending argument: {relative_stderr:?}"
    );
    assert!(
        !String::from_utf8_lossy(&relative.stdout).contains("is clean"),
        "must never print `is clean` for a path that does not exist"
    );

    let absolute_missing = cwd.join("there-is-no-such-project-dir-58-abs");
    let absolute = run_check(
        &cwd,
        absolute_missing.to_str().expect("path is valid UTF-8"),
    );
    assert!(
        !absolute.status.success(),
        "a nonexistent absolute path must fail, not report clean"
    );
    assert!(
        !String::from_utf8_lossy(&absolute.stdout).contains("is clean"),
        "must never print `is clean` for a path that does not exist"
    );
}

/// A directory that exists but holds no `.ck` module files must also hard-error
/// rather than report clean — the empty-closure guard `check_project` applies
/// even when the path itself resolved fine (an empty dir, or any future
/// regression that re-opens the `starts_with(app_root)` mismatch).
#[test]
fn an_existing_but_empty_directory_is_a_hard_error() {
    let dir = std::env::temp_dir().join(format!(
        "ck-check-empty-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .expect("system time after epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create empty temp dir");

    let out = run_check(
        dir.parent().expect("temp dir has a parent"),
        dir.file_name()
            .and_then(|n| n.to_str())
            .expect("dir name is valid UTF-8"),
    );

    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        !out.status.success(),
        "an empty directory must fail `ckc check`, not report clean"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("is clean"),
        "must never print `is clean` over zero loaded files; stdout was {stdout:?}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no source files"),
        "the empty-closure guard names the failure: {stderr:?}"
    );
}

/// Build (once) and locate the `ckc` binary, mirroring the sibling `_run.rs`
/// gates' `ck_binary()` helper (no docker needed here — `check` never touches
/// the container).
fn ck_binary() -> PathBuf {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root from ck_driver manifest dir")
            .to_path_buf();
        let ok = Command::new(env!("CARGO"))
            .args(["build", "-p", "ckc"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary");
    });
    find_near_exe("ckc").expect("`ckc` binary next to the test executable")
}

/// Search the test executable's ancestor directories for a sibling file
/// `name`.
fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
