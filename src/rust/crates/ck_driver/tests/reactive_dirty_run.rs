//! The **`reactive_dirty` exploration** gate: the UI reactivity law of
//! `plan_ui_reactivity.md` — Svelte-4-without-the-`$` as a COMPILE-TIME
//! dependency graph — hand-desugared to pure CkLang with ZERO actor
//! machinery and ZERO runtime dependency tracking (the `messaging` stone's
//! ring + codec + drain discipline carrying the reactivity law instead of
//! the transport law).
//!
//! State `{count, seen}`, derived `doubled = count * 2`, three view "nodes"
//! reading `{count}`, `{count via doubled}`, `{seen}`; a FIFO burst of
//! `Inc, Inc, Touch(2), Inc, Touch(2)` drained through a Mailbox ring, each
//! handler ending in its CONSTANT Table-P patch plan. The counters prove
//! PATCH PRECISION: `doubled` recomputed exactly once per `Inc` (never by
//! `Touch`), nodes 1+2 patched exactly by each `Inc`, node 3 patched exactly
//! ONCE — the second `Touch(2)` re-rendered the same bytes and was skipped
//! by the byte-equality check (the one runtime check in the design, O(slot),
//! not O(tree)). Any over- or under-render lands on a distinct non-42 exit
//! (10..17):
//!
//! - `reactive_dirty` → **exit 42**: final values AND patch precision held.
//!
//! Freestanding "Done when" properties mirror `messaging_run.rs`: empty
//! NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
//! binutils are hard requirements, so this is not `#[ignore]`d; a
//! process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The all-checks-passed arm of the stone's verdict fold: final state
/// (count=3, doubled=6, seen=2) and the four precision counters
/// (`rc_doubled`=3, p1=3, p2=3, p3=1) all held.
const EXPECTED_EXIT: i32 = 42;

/// The hand-desugared compile-time reactive graph re-renders EXACTLY the
/// nodes whose read-sets intersect each handler's write-set — exit 42.
#[test]
fn fn_main_rerenders_exactly_the_write_set_dependent_nodes() {
    let app_name = "reactive_dirty";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let (exit, _stdout, stderr) = run_ck_capture(&name, &app);

    // (1) exit 42 — final values and patch precision (a Touch patching a
    // count node, an Inc patching the seen node, a missed equality skip, or
    // a wrong final value lands on 10..17).
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the reactive_dirty `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}; stderr was:\n{stderr}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency.
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (3) no undefined symbols.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (4) no libc / `ck_rt` symbols — no Rust runs in the binary; the
    // reactive graph is CkLang constants, not a runtime.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (5) low KB.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding reactive_dirty binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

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

/// `readelf -d <binary>` output (the dynamic section; empty NEEDED is the FS
/// property). Requires host binutils.
fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm -u <binary>` output (undefined symbols; empty is the FS property).
fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("spawn `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm <binary>` output (all symbols; scanned for forbidden libc/`ck_rt` names).
fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("spawn `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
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
