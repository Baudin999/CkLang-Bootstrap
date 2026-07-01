//! The **test-fn execution + soft-assert observation** gate (slice P2.1,
//! `docs/impl/runtime/R1-executor-core.md`): `ckc test` on the real
//! `tests/corpus/soft_asserts` app, whose two `test fn`s each evaluate one soft
//! `Assert::equal` — one holding, one failing.
//!
//! This makes the assert model's load-bearing lock real, **both directions**
//! (`decisions-assert-model.md` · [[assert-as-meta-observation]]): a soft assert
//! is a NON-FATAL observation on the meta substrate — not an error, not a raised
//! panic. So we assert on the meta stream that
//!   (a) the passing test emits `AssertEvaluated { passed: true }` then
//!       `TestPassed`, and
//!   (b) the failing test emits `AssertEvaluated { passed: false }` then
//!       `TestFailed` — the `TestFailed` proving the body **ran to completion**
//!       (non-fatal continuation), not a crash.
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `arena_reclaim_run.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::MetaEvent;

use ck_driver::harness::reconcile;
use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running the `soft_asserts` app under `ckc test` emits a passing and a failing
/// soft-assert observation, and the failing test still runs to completion — the
/// non-fatal, meta-observation contract.
#[test]
fn soft_asserts_emit_pass_and_fail_observations_non_fatally() {
    let name = unique_name("ck-soft-assert");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("soft_asserts");

    // A failed test fails the suite, so `ckc test` exits non-zero — exactly one
    // of the two tests failed.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 1, "one of two tests failed, so the suite exits 1");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // Both tests started — the failing one did not stop the run.
    let started: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            MetaEvent::TestStarted { test_name, .. } => Some(test_name.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        started.contains(&"one_equals_one") && started.contains(&"one_equals_two"),
        "both test fns started, got {started:?}"
    );

    // The passing observation and the failing observation both landed — the real
    // evaluated booleans, not faked results.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: true, .. })),
        "a passing soft-assert observation must be present in {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: false, .. })),
        "a failing soft-assert observation must be present in {events:?}"
    );

    // The failing test still reached its end: a `TestFailed` was emitted for it
    // (non-fatal — the failed assert did not abandon the body).
    let failed_ran_to_completion = events.iter().any(
        |e| matches!(e, MetaEvent::TestFailed { test_name, .. } if test_name == "one_equals_two"),
    );
    assert!(
        failed_ran_to_completion,
        "the failing test must emit `TestFailed` (it ran to completion), got {events:?}"
    );

    // The harness reconciles the same verdict off the stream: 1 passed, 1 failed.
    let report = reconcile(&events);
    assert_eq!(report.passed_count(), 1, "exactly one test passed");
    assert_eq!(report.failed_count(), 1, "exactly one test failed");

    drop(guard);
}

/// Poll the bind-mount until the six-record stream (two tests × start + assert +
/// verdict) has decoded, or a generous deadline elapses.
fn read_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 6 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness (mirrors arena_reclaim_run.rs) ----------------------------------

/// `ckc --container <name> test <dir> --stdlib <repo stdlib>`, returning the exit
/// code.
fn run_ck(name: &str, dir: &Path) -> i32 {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib_old");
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

/// A process-unique container name so concurrent tests never contend.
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

/// Build (once) and locate the `ckc` binary plus its `libck_rt.a` floor library.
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
