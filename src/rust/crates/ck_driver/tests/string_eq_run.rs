//! The **`String == String` equality** gate (slice P2.5): `ckc test` on the real
//! `tests/corpus/string_eq` app, whose `test fn`s compare `String` values BOTH
//! directions — equal and unequal.
//!
//! A `String` value is a `(ptr, len)` pair (S2). The `==` in a desugared
//! `Assert::equal` is dispatched by the operands' value form (manifest typing): a
//! `String` operand lowers to a byte comparison — a length check then libc
//! `memcmp` (value `==` is a real byte compare, `[[project_type_vs_value_operators]]`).
//! This asserts, via the meta stream, both directions of the non-fatal soft-assert
//! contract ([[assert-as-meta-observation]]):
//!   - `strings_equal` — a passing string `==` (equal literals + a `+` concat
//!     compared to the literal it spells) emits `AssertEvaluated { passed: true }`
//!     then `TestPassed`;
//!   - `strings_differ` — a failing string `==` (`"a" == "b"`) emits
//!     `AssertEvaluated { passed: false }` then `TestFailed`, the `TestFailed`
//!     proving the body ran to completion (non-fatal continuation, not a crash).
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `soft_assert_run.rs`.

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

/// Running `string_eq` under `ckc test` compares `String` values byte-for-byte:
/// the equal-direction test passes (equal literals + a concat equal to its
/// literal) and the unequal-direction test fails non-fatally, running to
/// completion. So the suite exits `1` (one test failed) and the stream carries a
/// passing and a failing observation.
#[test]
fn string_equality_passes_and_fails_under_ckc_test() {
    let name = unique_name("ck-string-eq");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("string_eq");

    // One of the two tests failed (the unequal direction), so `ckc test` exits 1.
    let exit = run_ck(&name, &project);
    assert_eq!(
        exit, 1,
        "one of two string tests failed, so the suite exits 1"
    );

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
        started.contains(&"strings_equal") && started.contains(&"strings_differ"),
        "both string test fns started, got {started:?}"
    );

    // The passing observation landed — a real byte comparison of two equal
    // strings (literal == literal and concat == literal) evaluated `true`.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: true, .. })),
        "a passing string-equality observation must be present in {events:?}"
    );
    // The failing observation landed — `"a" == "b"` evaluated `false`.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: false, .. })),
        "a failing string-equality observation must be present in {events:?}"
    );

    // The failing test still reached its end (non-fatal): its `TestFailed` fired.
    let differ_ran_to_completion = events.iter().any(
        |e| matches!(e, MetaEvent::TestFailed { test_name, .. } if test_name == "strings_differ"),
    );
    assert!(
        differ_ran_to_completion,
        "the failing string test must emit `TestFailed` (it ran to completion), got {events:?}"
    );

    // The equal-direction test passed outright.
    let equal_passed = events.iter().any(
        |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "strings_equal"),
    );
    assert!(
        equal_passed,
        "the equal-direction string test must pass (literal + concat), got {events:?}"
    );

    // The harness reconciles the same verdict off the stream: 1 passed, 1 failed.
    let report = reconcile(&events);
    assert_eq!(report.passed_count(), 1, "exactly one string test passed");
    assert_eq!(report.failed_count(), 1, "exactly one string test failed");

    drop(guard);
}

/// Poll the bind-mount until the stream decodes. The two tests emit 2
/// `TestStarted` + 3 `AssertEvaluated` (two in `strings_equal`, one in
/// `strings_differ`) + 2 verdicts = 7 records; wait for at least 7.
fn read_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 7 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness (mirrors soft_assert_run.rs) ------------------------------------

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
