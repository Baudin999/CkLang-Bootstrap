//! The first **source-driven stdout** golden: `ck run <dir>` compiles a project
//! whose `fn main` calls a floor intrinsic and the program prints to stdout from
//! inside the container.
//!
//! The sibling `closure_run.rs` proves the *actor* entry path (lifecycle only, no
//! program output); this proves the `fn main` entry path actually prints. A
//! `-> Unit` `fn main` whose body is `StdoutLog::info("…")` lowers the string
//! literal to bytes, identifies the callee as the registered floor intrinsic
//! `StdoutLog::info`, maps it to the floor `ck_rt_write_stdout` leaf, and calls
//! it with `(ptr, len)` — so the container's binary writes the line to fd 1.
//! `docker exec` forwards the container's stdout to the `ck` process, which this
//! harness captures and asserts byte-for-byte (no trailing newline — the floor
//! leaf appends none).
//!
//! A second case prints a *different* literal: identical machinery, different
//! source string, proving the bytes flow from the literal through real lowering,
//! not from a hardcoded write. Docker is a hard requirement, so these are not
//! `#[ignore]`d; a process-unique container name plus a `Drop` guard keep them
//! parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// `mod App` with a `-> Unit` `fn main` that prints `text` through the concrete
/// `StdoutLog` provider (a direct provider call — no `Log`-interface dispatch,
/// which is a later slice). `{text}` is interpolated verbatim into the literal.
fn app_src(text: &str) -> String {
    // The `::String` coercion (letter-led, §1b) meets the direct
    // `StdoutLog::info(msg: String)` param (= `String<64>`) at the strict `fn`
    // boundary — values V4: a string literal buckets to a tight `String<N>`, and
    // §1a coerces nothing implicitly. `String` is bare because the alias carries
    // its bound (`String` IS `String<64>`).
    format!("mod App\n\nfn main() -> Unit {{ StdoutLog::info(\"{text}\"::String) }}\n")
}

/// `fn main` printing `"hello, world"` writes exactly those bytes to stdout —
/// the first time a CkLang program produces output.
#[test]
fn fn_main_prints_hello_world() {
    assert_prints("hello, world", b"hello, world");
}

/// The same machinery with a *different* literal prints *those* bytes — proof the
/// string flows from the source literal through real lowering, not a fixed write.
#[test]
fn fn_main_prints_a_different_literal() {
    assert_prints("ck works", b"ck works");
}

/// Compile + run an app whose `main` prints `literal`, asserting a clean exit and
/// that the captured container stdout is exactly `expected` (no trailing newline).
fn assert_prints(literal: &str, expected: &[u8]) {
    let name = unique_name("ck-stdout");
    let guard = Teardown::new(&name);
    let project = write_project(&app_src(literal));

    let (exit, stdout) = run_ck_capture(&name, &project);
    assert_eq!(
        exit,
        0,
        "the fn-main binary should compile, print, and exit 0 (stdout: {:?})",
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
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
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
    let dir = std::env::temp_dir().join(format!("ck-stdout-{}-{seq}", std::process::id()));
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
