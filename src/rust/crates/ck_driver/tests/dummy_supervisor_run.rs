//! The **dummy-supervisor spawn** gate: a plain `fn main` acts as a hand-written
//! supervisor and spawns the actor `Foo` (a sibling `Foo.ck`, `mod Foo`) THREE
//! times — no `actor Main`, no stdlib `Supervisor`/`Scheduler`, no synthesized
//! `Bootstrap` entry. It proves the corrected spawn model (owner, 2026-07-22):
//! spawning an actor is not a magic `spawn` operation, it is (1) allocate the
//! actor's region (`Arena::install()`) then (2) run its `spawn` init slot over
//! that memory (`Foo::Foo::spawn(region, id)`, the slot-fn law), done generically
//! and repeatably. The app's own `fn main` is the program entry (the supervisor);
//! `Bootstrap.ck` is only the default when an actor app declares no `fn main`.
//!
//! - `dummy_supervisor` → **exit 0**, stdout is `Foo spawned` × 3. Each `Foo`
//!   also verifies its own region round-trips its id (a wrong region would
//!   `Panic::raise` and crash the run), so a clean 3-line/exit-0 run is the
//!   proof the three actors each initialized in their OWN allocated memory.
//!
//! Freestanding "Done when" properties mirror `mailbox_run.rs`: empty NEEDED,
//! empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils are
//! hard requirements, so this is not `#[ignore]`d; a process-unique work name
//! plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// A clean supervisor run exits 0 (no region raised, the lifecycle completed).
const EXPECTED_EXIT: i32 = 0;

/// The exact stdout of three successful spawns.
const EXPECTED_STDOUT: &str = "Foo spawned\nFoo spawned\nFoo spawned\nBar spawned\n";

/// A `fn main` supervisor spawns `Foo` three times across a module boundary,
/// each `Foo` initializing its own region — freestanding, exit 0, three lines.
#[test]
fn a_fn_main_supervisor_spawns_an_actor_three_times_in_pure_cklang() {
    let app_name = "dummy_supervisor";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let (exit, stdout, stderr) = run_ck_capture(&name, &app);
    let stdout = String::from_utf8_lossy(&stdout).into_owned();

    // (1) exit 0 — every Foo's own-region round-trip held (a wrong region raises
    // and crashes with 101).
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the `{app_name}` supervisor should exit {EXPECTED_EXIT}; stderr was:\n{stderr}"
    );

    // (2) three spawns, three lines — the actor's init ran once per spawn.
    assert_eq!(
        stdout, EXPECTED_STDOUT,
        "the supervisor should spawn `Foo` three times (three `Foo spawned` lines); stdout was:\n{stdout}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (3) empty NEEDED — no dynamic dependency (the whole supervisor + actor is
    // lowered CkLang over machine ops).
    let dynamic = readelf_d(&binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );

    // (4) no undefined symbols.
    let undefined = nm_undefined(&binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );

    // (5) no libc / `ck_rt` symbols — no Rust runs; CkLang spawns its own actors.
    let symbols = nm_all(&binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }

    // (6) low KB.
    let size = std::fs::metadata(&binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding supervisor binary should be low KB, was {size} bytes"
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
