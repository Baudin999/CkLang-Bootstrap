//! The **interface-dispatch** stdout golden: `ck run <dir>` on a `fn main` that
//! calls an effect's *interface* op (`Log::info("…")`, not the concrete provider
//! `StdoutLog::info`) compiles, runs in the container, and prints.
//!
//! The sibling `stdout_run.rs` proves the *concrete-provider* call path
//! (`StdoutLog::info` → `Resolution::Item(Fn)`). This proves the *interface* path:
//! `Log::info` resolves to `Resolution::Op(OpId)`, and the driver's compile-time
//! DI tree-search binds that op to its **sole** provider (`StdoutLog`, the only
//! `mod … provides Log` in the injected stdlib), then feeds the resulting `FnId`
//! into the *same* intrinsic lowering (`ck_rt_write_stdout`) the concrete call
//! uses. So the container's binary writes the line to fd 1 with no concrete
//! provider named at the call site — the binding is forced by sole-impl, not a
//! call-site string match.
//!
//! A second case prints a *different* literal: identical machinery, different
//! source string, proving the bytes flow from the literal through real lowering
//! and dispatch, not a hardcoded write. Docker is a hard requirement, so these
//! are not `#[ignore]`d; a process-unique container name plus a `Drop` guard keep
//! them parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// `mod App` with a `-> Unit` `fn main` that prints `text` through the **`Log`
/// interface** op — `Log::info`, resolved to `StdoutLog` by compile-time
/// sole-impl dispatch (no concrete provider named here). `{text}` is interpolated
/// verbatim into the literal.
fn app_src(text: &str) -> String {
    format!("mod App\n\nfn main() -> Unit {{ Log::info(\"{text}\") }}\n")
}

/// `fn main` calling the interface op `Log::info("dispatched")` writes exactly
/// those bytes to stdout — the first time an *interface* call (not a concrete
/// provider) produces output, via sole-impl dispatch to `StdoutLog`.
#[test]
fn log_interface_dispatches_and_prints() {
    assert_prints("dispatched", b"dispatched");
}

/// The same dispatch machinery with a *different* literal prints *those* bytes —
/// proof the string flows from the source literal through real lowering and the
/// `OpId → FnId` dispatch, not a fixed write.
#[test]
fn log_interface_prints_a_different_literal() {
    assert_prints("via interface", b"via interface");
}

/// Compile + run an app whose `main` prints `literal` via `Log::info`, asserting a
/// clean exit and that the captured container stdout is exactly `expected` (no
/// trailing newline).
fn assert_prints(literal: &str, expected: &[u8]) {
    let name = unique_name("ck-log-iface");
    let guard = Teardown::new(&name);
    let project = write_project(&app_src(literal));

    let (exit, stdout) = run_ck_capture(&name, &project);
    assert_eq!(
        exit,
        0,
        "the interface-dispatch binary should compile, print, and exit 0 (stdout: {:?})",
        String::from_utf8_lossy(&stdout)
    );
    assert_eq!(
        stdout.as_slice(),
        expected,
        "stdout should be exactly the literal's bytes with no trailing newline"
    );
    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ck --container <name> run <dir> --stdlib <repo stdlib>`, capturing stdout and
/// returning `(exit_code, stdout_bytes)`. `docker exec` forwards the container
/// program's stdout to this process, so the captured bytes are the program's.
fn run_ck_capture(name: &str, dir: &Path) -> (i32, Vec<u8>) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib_old");
    let output = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "run",
        ])
        .arg(dir)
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

/// Write a single `App.ck` into a fresh per-call temp project directory and
/// return that directory.
fn write_project(source: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-log-iface-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    std::fs::write(dir.join("App.ck"), source).expect("write App.ck");
    dir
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

/// Build (once) and locate the `ckc` binary plus its `libck_rt.a` floor library,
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
            .args(["build", "-p", "ckc", "-p", "ck_rt"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary and floor library");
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
