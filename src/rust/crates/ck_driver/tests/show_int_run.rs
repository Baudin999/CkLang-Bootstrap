//! The **`Show::show` itoa** gate: `tests/corpus/show_int` is a real app whose
//! `Main` `spawn` renders unsigned integers to decimal text through the
//! pure-CkLang `Show::show` renderer in `Prelude.ck` and logs one per line.
//!
//! `Show::show` is CkLang over the floor — a `while<20>` digit drain over
//! `Div`/`Rem`, each digit an ASCII byte (`Floor::ireduce` to `u8`), the filled
//! tail paired into a `String` by `Bytes::as_str`. No Rust formatter, no new
//! intrinsic. This gate proves the arithmetic is exact across the interesting
//! cases — zero (the units digit is written unconditionally), a single digit, a
//! byte's max, and the `u16`/`u32`/`u64` maxima — by pinning the exact stdout.
//!
//! It also exercises the **bare** `Show::show(x)` call surface, whose trait type
//! parameter is inferred from the argument type (the same coherence dispatch the
//! turbofish `Show<T>::show(x)` uses). Docker + the freestanding pipeline are
//! hard requirements, as for `counter_run.rs`; a process-unique work name plus a
//! `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// A clean run exits 0 — every render succeeded, no raise.
const EXPECTED_EXIT: i32 = 0;

/// The exact stdout: the six rendered values, one per line, in `spawn` order —
/// `0` (units digit written unconditionally), a single digit, the `u8`/`u16`/
/// `u32` maxima, and a `u64` interior value with interior zeros.
const EXPECTED_STDOUT: &str = "0\n7\n255\n65535\n4294967295\n1000000\n";

#[test]
fn show_renders_each_unsigned_width_to_exact_decimal_text() {
    let app_name = "show_int";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let (exit, stdout, stderr) = run_ck_capture(&name, &app);
    let stdout = String::from_utf8_lossy(&stdout).into_owned();

    assert_eq!(
        exit, EXPECTED_EXIT,
        "the `{app_name}` run should exit {EXPECTED_EXIT}; stderr was:\n{stderr}"
    );
    assert_eq!(
        stdout, EXPECTED_STDOUT,
        "`Show::show` should render each unsigned width to exact decimal text; stdout was:\n{stdout}"
    );

    drop(guard);
}

// -- harness (verbatim from `counter_run.rs`) --------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
/// capturing both streams and returning `(exit_code, stdout_bytes, stderr)`.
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

/// A process-unique work name so concurrent tests never contend.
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

/// Build (once) and locate the `ckc` binary, returning the binary's path.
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
