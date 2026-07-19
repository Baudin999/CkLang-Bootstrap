//! The **dogfood probe** gate: `ckc test` on the real `tests/corpus/dogfood_tests`
//! app, whose `test fn`s were written to test the BOUNDARIES of CkLang's own
//! testing library (`test fn` + `Assert` + `ckc test`) against the newly-landed
//! stdlib units (`RouteParser`, `Wayward`, `Alloc`, `Net`/`Udp`).
//!
//! The app ships ONLY the probes that PASS; this run test pins that all-green
//! result so the working slice of native testing does not regress. The WALLS the
//! probe found are recorded here (they are the real deliverable — a wall found
//! and named is the success condition, not a thing to fix):
//!
//!   - `Alloc::os_acquire` inside a `test fn` body → `codegen failed: unsupported
//!     Floor IR form`. The mmap floor leaf is not lowered on the test-fn
//!     emission path (it IS on the `fn main` path — every `io_*` corpus app uses
//!     it). This is the ROOT wall: it blocks every probe needing a scratch
//!     buffer — `RouteParser::match_route` (which `os_acquires` a 64-byte frame
//!     internally), `parse_int` (needs a span `Region`), file-IO write/read,
//!     socket send/recv.
//!   - A `Region`-typed `test fn` PARAMETER → the same `unsupported Floor IR
//!     form`. Test-fn params resolve only as effect/mock interfaces (the `Log`
//!     precedent), not as data regions, so a buffer cannot be injected around
//!     the `os_acquire` wall either.
//!   - `Assert::guard(...)` → E0503 (effect `Assert` has no provider for
//!     `guard`); `Assert::any(...)` → E0301 (no member `any` in effect
//!     `Assert`). Both clean COMPILE errors — neither a silent no-op.
//!
//! What SURVIVES and is asserted here: pure stdlib logic that touches no memory
//! (`Wayward::rotate`), and the raw syscall LEAVES (`openat`/`socket`/`close`),
//! which DO lower in a test fn — the wall is memory acquisition, not syscalls.
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container work dir plus a `Drop`
//! guard keep it parallel-safe and leak-free — mirroring `soft_assert_run.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_wire::MetaEvent;

use ck_driver::harness::reconcile;
use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// The three `test fn`s in the app; all pass.
const EXPECTED_TESTS: &[&str] = &[
    "rotate_walks_a_full_cycle",
    "file_open_and_close_work_without_a_buffer",
    "udp_socket_open_and_close_work_without_a_buffer",
];

/// Running the `dogfood_tests` app under `ckc test` runs all three surviving
/// probes green: every `test fn` starts, every soft assert holds
/// (`AssertEvaluated { passed: true }`, none false), each emits `TestPassed`,
/// and the suite exits 0.
#[test]
fn dogfood_probes_run_all_green_under_ckc_test() {
    let name = unique_name("ck-dogfood");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("dogfood_tests");

    // All probes pass, so `ckc test` exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "every dogfood probe passes, so the suite exits 0");

    // 3 started + 8 asserts (4 + 2 + 2) + 3 passed = 14 records.
    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE), 14);

    // Every test started.
    let started: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            MetaEvent::TestStarted { test_name, .. } => Some(test_name.as_str()),
            _ => None,
        })
        .collect();
    for t in EXPECTED_TESTS {
        assert!(
            started.contains(t),
            "test fn `{t}` must have started, got {started:?}"
        );
    }

    // Every soft assert held — a passing observation is present, and NO failing
    // one is (the surviving probes are all-green by construction).
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: true, .. })),
        "a passing soft-assert observation must be present in {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: false, .. })),
        "no failing soft-assert observation may appear in {events:?}"
    );

    // Every test reached its verdict with a pass.
    for t in EXPECTED_TESTS {
        assert!(
            events
                .iter()
                .any(|e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == t)),
            "test fn `{t}` must emit `TestPassed`, got {events:?}"
        );
    }

    // The harness reconciles the same verdict off the stream: 3 passed, 0 failed.
    let report = reconcile(&events);
    assert_eq!(report.passed_count(), 3, "all three probes passed");
    assert_eq!(report.failed_count(), 0, "no probe failed");

    drop(guard);
}

/// Poll the bind-mount until `expected` records have decoded, or a generous
/// deadline elapses (returning what streamed so an assert fails honestly).
fn read_stream(path: &Path, expected: usize) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= expected || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness (mirrors soft_assert_run.rs) -------------------------------------

/// `ckc --container <name> test <dir> --stdlib <repo stdlib>`, returning the exit
/// code.
fn run_ck(name: &str, dir: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            name,
            "test",
        ])
        .arg(dir)
        .arg("--stdlib")
        .arg(&stdlib)
        .status()
        .expect("spawn the `ckc` binary")
        .code()
        .expect("`ckc` exited with a status code")
}

/// Removes this run's work subdir on drop (the shared container persists).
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
        let _ = std::fs::remove_dir_all(work_dir_for(&self.name));
    }
}

/// A process-unique container work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// The repo root, four parents above this crate's manifest dir.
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

/// Build (once) and locate the `ckc` binary next to the test executable.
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
