//! The **`MA3a` `Mailbox.ck`** gate (`plan.md` row 14c's first checkpoint): the
//! bounded FIFO ring in PURE CkLang — a pre-allocated region of N slots
//! recycled by head/tail advance (NEVER a per-message allocation) — proves
//! FIFO order and wraparound, and the locked mailbox-full decision
//! (`docs/decisions/decisions-scheduler-model.md`: full = raise, never backpressure) fires
//! as a REAL LC10 crash.
//!
//! Two fixtures:
//!
//! - `mailbox_ring` → **exit 42**: four enqueues fill a capacity-4 ring
//!   (`len == 4`), two dequeues drain the OLDEST two (FIFO, not LIFO), two
//!   more enqueues WRAP the tail through recycled slots, four dequeues drain
//!   across the wrap in arrival order, `len == 0` at the end — every value
//!   proven by full-width `==` (distinct primes; any wrong order lands on a
//!   distinct non-42 exit).
//! - `mailbox_full` → **exit 101** (the `arena_oom` crash-twin pattern):
//!   enqueuing capacity+1 raises `MailboxFull::NoFreeSlot` at the send site;
//!   untrapped, the raise BREAKS the stack (the tail `Floor::write_bytes` never runs
//!   — empty stdout) and the entry boundary reports `<error>: <hint>` on
//!   stderr. This gate also pins the `MA3a` cross-module may-raise closure:
//!   the app's `main` gets a post-call cell check on a raising fn from
//!   ANOTHER module.
//!
//! Freestanding "Done when" properties mirror `bytes_roundtrip_run.rs`:
//! empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker +
//! host binutils are hard requirements, so this is not `#[ignore]`d; a
//! process-unique work name plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

/// The all-checks-passed arm of the ring stone's proof `match` chain.
const EXPECTED_EXIT: i32 = 42;

/// The LC10 crash exit code an unhandled raise terminates the process with.
const CRASH_EXIT: i32 = 101;

/// FIFO order + wraparound through the pure CkLang `Mailbox.ck` ring —
/// freestanding, exit 42.
#[test]
fn fn_main_roundtrips_fifo_messages_through_the_cklang_mailbox_ring() {
    let app_name = "mailbox_ring";
    let name = unique_name(&format!("ck-{app_name}"));
    let guard = Teardown::new(&name);
    let app = corpus_app(app_name);

    let (exit, _stdout, stderr) = run_ck_capture(&name, &app);

    // (1) exit 42 — the exact-value FIFO/wraparound proof chain's happy arm.
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the Mailbox-ring `-> Int` main `{app_name}` should exit {EXPECTED_EXIT}; stderr was:\n{stderr}"
    );

    // The linked binary lands in the container bind-mount, named after the app dir.
    let binary = ck_driver::run::work_dir_for(&name).join(app_name);
    assert!(
        binary.is_file(),
        "the linked freestanding binary should exist at {}",
        binary.display()
    );

    // (2) empty NEEDED — no dynamic dependency (`Mailbox.ck` is lowered
    // CkLang over machine ops; its full/empty raises link the CkLang floor).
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

    // (4) no libc / `ck_rt` symbols.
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
        "a freestanding Mailbox-ring binary should be low KB, was {size} bytes"
    );

    drop(guard);
}

/// Enqueuing capacity+1 raises `MailboxFull::NoFreeSlot` (the locked
/// no-backpressure decision); untrapped, the raise crashes the run: stderr
/// names the error type + hint, exit is 101, and the raise BROKE the stack —
/// the post-raise `Floor::write_bytes` never runs (stdout stays empty).
#[test]
fn a_send_into_a_full_mailbox_raises_and_crashes_with_the_report() {
    let name = unique_name("ck-mailbox-full");
    let guard = Teardown::new(&name);
    let app = corpus_app("mailbox_full");

    let (exit, stdout, stderr) = run_ck_capture(&name, &app);

    // (1) exit 101 — the LC10 crash exit, not a segfault (139) and not 0.
    assert_eq!(
        exit, CRASH_EXIT,
        "an untrapped mailbox-full raise must exit {CRASH_EXIT}; stderr was:\n{stderr}"
    );
    // (2) the crash report on stderr: `<error>: <hint>` — the raised payload
    // type's display name and Mailbox.ck's mandatory hint String.
    assert!(
        stderr.contains("MailboxFull::NoFreeSlot"),
        "stderr should name the raised error type; was:\n{stderr}"
    );
    assert!(
        stderr.contains("ring is full"),
        "stderr should carry the raise's hint; was:\n{stderr}"
    );
    // (3) the raise BROKE the stack across the module boundary: the tail
    // `Floor::write_bytes(1, "unreachable…" words)` never ran.
    assert!(
        stdout.is_empty(),
        "no stdout may be written past the mailbox-full raise; got {:?}",
        String::from_utf8_lossy(&stdout)
    );

    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <name> run <app> --stdlib <repo>/tests/corpus/stdlib`,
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

/// Build (once) and locate the `ckc` binary plus its freestanding crt object,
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
