//! The **test-path generic-stamps** gate (slice w2-testgen): `ckc test` on the
//! real `tests/corpus/alloc_rw_test_fn` app, whose one `test fn` acquires an OS
//! region and round-trips a byte through the GENERIC `Alloc::write::<u8>` /
//! `Alloc::read::<u8>` — the typed doorway over the `Floor::store`/`load` leaves.
//!
//! Before this slice a generic call in a `test fn` body lowered without a
//! monomorphization stamp and died in codegen ("unsupported Floor IR form" at
//! `Alloc.ck`'s `Floor::load::<T>`); the SAME code under `fn main` compiled and
//! ran. This asserts, via the meta stream, that the `test fn` path now stamps
//! generic calls exactly as a fn-main body does — one mechanism, no divergent
//! test path: the test starts, its single soft assert PASSES (the byte read back
//! at offset 0 equals the byte written), and it exits `0`.
//!
//! The proof is layered end-to-end: `Alloc::os_acquire` returns a `Region`
//! record BY VALUE into the test body (the FC-a record-ABI layouts now thread
//! through the test entry body too), `Alloc::write::<u8>` / `Alloc::read::<u8>`
//! are stamped at `::<u8>` through the one shared `MonoTable`, and their bodies'
//! `Floor::store`/`load` machine leaves lower at genuine byte width.
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `record_fields_run.rs`.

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

/// Running `alloc_rw_test_fn` under `ckc test` compiles the generic
/// `Alloc::write::<u8>` / `Alloc::read::<u8>` calls in the `test fn` body (they
/// stamp like any fn-main generic call now), and the byte round-trips: the
/// single soft assert passes, so the suite exits `0` and the stream carries the
/// test's started + passing observations with no failing one.
#[test]
fn generic_alloc_calls_stamp_and_round_trip_under_ckc_test() {
    let name = unique_name("ck-alloc-rw-testfn");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("alloc_rw_test_fn");

    // The generic calls compile + the byte round-trips, so `ckc test` exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(
        exit, 0,
        "the byte round-trips through the generic Alloc read/write, so the suite exits 0"
    );

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // The test started and was not abandoned.
    assert!(
        events.iter().any(|e| matches!(
            e,
            MetaEvent::TestStarted { test_name, .. }
                if test_name == "a_byte_round_trips_through_generic_alloc"
        )),
        "the generic-alloc test fn started, got {events:?}"
    );

    // The single soft-assert observation passed — the read-back byte matched.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: true, .. })),
        "a passing byte-round-trip observation must be present in {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: false, .. })),
        "no observation may fail, got {events:?}"
    );

    // The test ran to a passing verdict.
    assert!(
        events.iter().any(|e| matches!(
            e,
            MetaEvent::TestPassed { test_name, .. }
                if test_name == "a_byte_round_trips_through_generic_alloc"
        )),
        "the generic-alloc test fn must pass (the byte read back == written), got {events:?}"
    );

    // The harness reconciles the same verdict off the stream: 1 passed, 0 failed.
    let report = reconcile(&events);
    assert_eq!(report.passed_count(), 1, "the one test passed");
    assert_eq!(report.failed_count(), 0, "no test failed");

    drop(guard);
}

/// Poll the bind-mount until the three-record stream has decoded, or a generous
/// deadline elapses. The one test emits 1 `TestStarted` + 1 `AssertEvaluated` +
/// 1 `TestPassed` = 3 records; wait for that many.
fn read_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 3 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness (mirrors record_fields_run.rs) ----------------------------------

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

/// Build (once) and locate the `ckc` binary.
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
