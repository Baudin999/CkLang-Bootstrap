//! The **MA1.2 bound-ENFORCEMENT** gate (the `arena_oom` twin): a `while<N>`
//! whose condition never goes false runs exactly N iterations, then the loop
//! guard's exceeded path calls the live stdlib's `Bounds::exceeded` — a
//! **real raise through the LC10 machinery**
//! (`Panic::raise(IterationBound::Exceeded, …)`), observed at the entry
//! boundary — never a spin (the exact CPU burn docs/decisions/decisions-scheduler-model.md
//! bans: an unenforced declared bound would let the loop run forever) and
//! never a silent exit 0.
//!
//! `while_bound_exceeded`'s `fn main` loops `while<4>` on a condition its
//! body keeps true; with no `trap` installed anywhere in the calling stack,
//! the pending raise propagates (the guard's injected call is followed by
//! the pass-emitted LC10 cell check) to the freestanding `ck_entry`
//! boundary, which reports `<error>: <hint>` on **stderr** and exits **101**
//! (`CRASH_EXIT`). This gates the raise-on-exceed semantics.
//!
//! Docker is a hard requirement, so this is not `#[ignore]`d; a
//! process-unique work dir plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The LC10 crash exit code an unhandled raise terminates the process with.
const CRASH_EXIT: i32 = 101;

/// Passing the declared `while<4>` bound raises `IterationBound`, the
/// untrapped raise crashes the run: stderr names the error type + hint, exit
/// is 101, and the post-loop `Floor::write_bytes` never runs (stdout stays empty).
#[test]
fn passing_the_declared_while_bound_raises_and_crashes_with_the_report() {
    let name = unique_name("ck-while-exceeded");
    let guard = Teardown::new(&name);
    let app = corpus_app("while_bound_exceeded");

    let (exit, stdout, stderr) = run_ck_capture(&name, &app);

    // (1) exit 101 — the LC10 crash exit: the loop TERMINATED (no spin), via
    // the raise, not a segfault (139) and not a silent 0.
    assert_eq!(
        exit, CRASH_EXIT,
        "an untrapped bound-exceeded raise must exit {CRASH_EXIT}; stderr was:\n{stderr}"
    );
    // (2) the crash report on stderr: `<error>: <hint>` — the raised payload
    // type's display name and Bounds.ck's mandatory hint String.
    assert!(
        stderr.contains("IterationBound::Exceeded"),
        "stderr should name the raised error type; was:\n{stderr}"
    );
    assert!(
        stderr.contains("iteration bound `while<N>` was exceeded"),
        "stderr should carry the raise's hint; was:\n{stderr}"
    );
    // (3) the raise BROKE the stack: the tail `Floor::write_bytes` never ran.
    assert!(
        stdout.is_empty(),
        "no stdout may be written past the bound raise; got {:?}",
        String::from_utf8_lossy(&stdout)
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// capturing both streams and returning `(exit_code, stdout_bytes, stderr)`.
/// `docker exec` forwards the container program's stdout/stderr to this
/// process; `ckc`'s own progress lines ride stderr too, so the assertions
/// match on `contains`, never equality.
fn run_ck_capture(name: &str, app: &Path) -> (i32, Vec<u8>, String) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let output = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(app)
        .arg("--stdlib")
        .arg(&stdlib)
        .output()
        .expect("spawn the `ckc` binary");
    (
        output
            .status
            .code()
            .expect("`ck` exited with a status code"),
        output.stdout,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Removes this run's work subdir on drop. The shared container persists across
/// gates (many share it), so teardown only reclaims this run's per-run state.
struct Teardown {
    name: String,
}

impl Teardown {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(ck_driver::run::work_dir_for(&self.name));
    }
}

/// A process-unique container name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_app(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
}

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

/// Build (once) and locate the `ckc` binary plus its floor library / crt object,
/// returning the binary's path.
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

/// Search the test executable's ancestor directories for a sibling file `name`.
fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
