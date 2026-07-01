//! The **record construction + field projection** gate (slice P2.2): `ckc test`
//! on the real `tests/corpus/record_fields` app, whose three `test fn`s each
//! build a record INLINE and assert a projected field.
//!
//! A record is static frame layout (`docs/impl/memory-model/arenas.md`): a fixed
//! slot sized as the sum of its fields, each at a compile-time-known offset.
//! Construction writes each field into the slot; projection `r.f` reads it back
//! from the field's offset. This asserts, via the meta stream, that every
//! record-field assert PASSES — the field values round-trip through the layout:
//!   - `point_projects_fields` reads two `Int` fields at offsets 0 and 8;
//!   - `string_field_shifts_offsets` reads a trailing `Int` at the offset a
//!     16-byte `String` field pushed it to (proving String fields embed).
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

/// Running `record_fields` under `ckc test` passes every record-field assert:
/// each inline record is built, its field read back at the right offset, and the
/// `Int` comparison holds — so the suite exits `0` and the stream carries the
/// two tests' passing observations with no failing one.
#[test]
fn record_field_projections_pass_under_ckc_test() {
    let name = unique_name("ck-record-fields");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("record_fields");

    // Every test passes, so `ckc test` exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "all record-field tests pass, so the suite exits 0");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // Both tests started and neither was abandoned.
    let started: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            MetaEvent::TestStarted { test_name, .. } => Some(test_name.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        started.contains(&"point_projects_fields")
            && started.contains(&"string_field_shifts_offsets"),
        "both record-field test fns started, got {started:?}"
    );

    // Every soft-assert observation passed — the projected field values matched.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: true, .. })),
        "a passing record-field observation must be present in {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: false, .. })),
        "no record-field assert may fail, got {events:?}"
    );

    // The `String`-field record's trailing `Int` read back at the shifted offset:
    // its test passed to completion.
    let string_shift_passed = events.iter().any(
        |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "string_field_shifts_offsets"),
    );
    assert!(
        string_shift_passed,
        "the String-field-offset test must pass (Int read back past the String), got {events:?}"
    );

    // The harness reconciles the same verdict off the stream: 2 passed, 0 failed.
    let report = reconcile(&events);
    assert_eq!(report.passed_count(), 2, "both tests passed");
    assert_eq!(report.failed_count(), 0, "no test failed");

    drop(guard);
}

/// Poll the bind-mount until the seven-record stream has decoded, or a generous
/// deadline elapses. The two tests emit 2 `TestStarted` + 3 `AssertEvaluated`
/// (two asserts + one) + 2 verdicts = 7 records; wait for that many.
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
