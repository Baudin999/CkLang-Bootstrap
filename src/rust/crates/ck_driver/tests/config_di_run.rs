//! The **config-driven provider selection** gate (slice E1): `ckc run` on a
//! two-provider app consults `config.{env}.ck` to break the tie.
//!
//! The `Log` interface has two providers in the `tests/corpus/config_di`
//! closure — the stdlib `StdoutLog` and the app-local `NullLog` — so resolving
//! `Log::info` is a multi-provider tie the compiler will not silently break
//! (docs/effects.md · "Resolving an effect to a provider"). Two cases prove the
//! tie-break both ways:
//!
//!   - **config present** (`config_di`, ships `config.dev.ck: Log <- StdoutLog`):
//!     the call dispatches to the CONFIGURED provider `StdoutLog` and prints its
//!     line to stdout. `NullLog` (a no-op sink) would print nothing, so the exact
//!     stdout bytes are the observable that the configured provider — not the
//!     other — ran.
//!   - **config absent** (`config_di_ambiguous`, ships no config): the same call
//!     is an E0504 resolution error at compile time — a rendered diagnostic and a
//!     non-zero exit, never a silent pick and never a codegen panic.
//!
//! The negative case fails before the container is ever touched (compile-time
//! resolution), so it needs no Docker; the positive case runs the binary in the
//! `ckc` container, so Docker is a hard requirement for it (not `#[ignore]`d). A
//! process-unique container name plus a `Drop` guard keep them parallel-safe and
//! leak-free, mirroring `log_interface_run.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The configured run prints exactly the configured provider's line: `config.dev.ck`
/// binds `Log <- StdoutLog`, so `Log::info("config selected StdoutLog")` dispatches
/// to `StdoutLog` and writes those bytes to stdout (the local `NullLog` sink would
/// have written nothing) — proving config selected the intended provider.
#[test]
fn config_selects_stdout_provider_and_prints() {
    let name = unique_name("ck-config-di");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("config_di");

    let (exit, stdout, stderr) = run_ck_capture(&name, &project);
    assert_eq!(
        exit,
        0,
        "config-selected run should compile, print, and exit 0 (stderr: {})",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(
        stdout.as_slice(),
        b"config selected StdoutLog",
        "stdout should be exactly the configured StdoutLog provider's line"
    );

    drop(guard);
}

/// The same two-provider app with NO `config.{env}.ck` cannot resolve `Log::info`:
/// the compiler rejects it with E0504 at compile time — a non-zero exit and the
/// rendered diagnostic on stderr, and nothing on stdout (no silent pick, no
/// codegen panic). This fails before the container, so it needs no Docker.
#[test]
fn ambiguous_without_config_is_a_resolution_error() {
    let name = unique_name("ck-config-di-amb");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("config_di_ambiguous");

    let (exit, stdout, stderr) = run_ck_capture(&name, &project);
    assert_ne!(exit, 0, "an unbroken provider tie must fail the run");
    assert!(
        stdout.is_empty(),
        "no provider is silently picked, so nothing is printed (stdout: {:?})",
        String::from_utf8_lossy(&stdout)
    );
    let rendered = String::from_utf8_lossy(&stderr);
    assert!(
        rendered.contains("E0504"),
        "the ambiguity is the E0504 resolution diagnostic, got: {rendered}"
    );

    drop(guard);
}

// -- harness (mirrors log_interface_run.rs) ----------------------------------

/// `ckc --container <name> run <dir> --stdlib <repo stdlib>`, capturing stdout
/// and stderr and returning `(exit_code, stdout_bytes, stderr_bytes)`.
fn run_ck_capture(name: &str, dir: &Path) -> (i32, Vec<u8>, Vec<u8>) {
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
            .expect("`ckc` exited with a status code"),
        output.stdout,
        output.stderr,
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
