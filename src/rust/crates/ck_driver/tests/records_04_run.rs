//! The **`records_04` actor round-trip** gate (the owner's mandate, 2026-07-24):
//! a whole `Person` record — two bounded Strings + a nested `Address` with its
//! bare-union tag, 88 bytes — crosses the actor boundary INSIDE a message,
//! is mutated in the receiving actor with the `records_03` `with` / `with mut`
//! sequence, and crosses BACK inside the `Reply` to the Requester's receive
//! slot, which asserts every field.
//!
//! - The reply route is a `replyTo: ActorRef<T>` field carried IN the message
//!   (owner ruling — ids are message fields, §4; correlation is manual).
//! - The payload law does the crossing both ways: block sizing off the message
//!   record's ABI width, copy-in at enqueue, delivery at dispatch.
//!
//! Proof: **exit 0**, stdout `roundtrip: 42\n` — the Requester's
//! field-by-field assertions over the RETURNED record (changed fields changed:
//! clown/5 + Billing; untouched fields untouched: deVries/7 and the replaced
//! address's 11/2/6), then both actors self-stop and the registry empties.
//!
//! Freestanding "Done when" properties mirror `dummy_supervisor_run.rs`: empty
//! NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
//! are hard requirements, so this is not `#[ignore]`d; a process-unique work name
//! plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// A clean run exits 0 (both messages delivered, no raise).
const EXPECTED_EXIT: i32 = 0;

/// The exact stdout: the Requester's verdict over the returned record — 42
/// iff every changed field changed AND every untouched field survived.
const EXPECTED_STDOUT: &str = "roundtrip: 42\n";

/// Bootstrap starts `Main`, whose `spawn` sends a whole `Person` to the
/// mutation actor with the reply route riding IN the message; the mutated
/// record comes back and every field is asserted — freestanding, exit 0,
/// `roundtrip: 42`.
#[test]
fn a_record_crosses_the_actor_boundary_is_mutated_and_comes_back() {
    let app_name = "records_04";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let (exit, stdout, stderr) = run_ck_capture(&name, &app);
    let stdout = String::from_utf8_lossy(&stdout).into_owned();

    // (1) exit 0 — both messages delivered, the lifecycle completed.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the `{app_name}` run should exit {EXPECTED_EXIT}; stderr was:\n{stderr}"
    );

    // (2) the round trip completed and every field assertion held.
    assert_eq!(
        stdout, EXPECTED_STDOUT,
        "the mutated Person should come back and every field assertion hold (roundtrip: 42); stdout was:\n{stdout}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (3) empty NEEDED — no dynamic dependency (the whole supervisor + actors are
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

// -- harness (verbatim from `dummy_supervisor_run.rs`) -----------------------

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
