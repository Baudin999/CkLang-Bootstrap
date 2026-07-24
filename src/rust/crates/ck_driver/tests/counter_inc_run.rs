//! The **`counter_inc` payload** gate (the owner's hand-authored payload-slice
//! kill, 2026-07-24): a SUM-TYPE message (`CounterMessage { Inc(Int), Report }`)
//! crosses the mailbox ring AS ITS VALUE — block sizing off the union frame,
//! copy-in at enqueue, delivery at dispatch.
//!
//! - `Main` sends five DISTINCT increments through the owner's module-qualified
//!   namespaced constructors (`Counter::CounterMessage::Inc(1..5)`) plus the
//!   bare-variant value `Counter::CounterMessage::Report`; each payload is
//!   copied into the instance's mailbox ring block at enqueue and delivered to
//!   `receive<Inc>` as the message value at dispatch.
//! - `receive<Inc>` reads the payload with the ordinary payload `match` and
//!   ADDS it to the persistent state — never `+ 1` — so only real payload
//!   crossing can produce the sum.
//!
//! Proof: **exit 0**, stdout `counted to: 15\n` (1+2+3+4+5) — a dropped,
//! zeroed, or mis-offset payload cannot print 15.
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

/// The exact stdout: five payload-carrying `Inc`s accumulate their VALUES into
/// the actor's persistent state, and the final `Report` observes the sum.
const EXPECTED_STDOUT: &str = "counted to: 15\n";

/// Bootstrap starts `Main`, whose `spawn` sends five payload-carrying `Inc`s
/// and a `Report`; the payloads cross the ring as values and sum to 15 —
/// freestanding, exit 0, `counted to: 15`.
#[test]
fn a_sum_type_message_payload_crosses_the_mailbox_ring_as_its_value() {
    let app_name = "counter_inc";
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

    // (2) five payload VALUES accumulate into ONE persistent state (1+2+3+4+5).
    assert_eq!(
        stdout, EXPECTED_STDOUT,
        "five payload-carrying `Inc`s should sum into the actor's persistent state and `Report` observe `15`; stdout was:\n{stdout}"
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
