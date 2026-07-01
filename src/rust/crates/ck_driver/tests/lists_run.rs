//! The **list construction + index-read** gate (slice P2.4): `ckc test` on the
//! real `tests/corpus/lists` app, whose `test fn`s build list literals and read
//! elements back by index.
//!
//! A bootstrap list is a growable arena-backed interim (`docs/impl/memory-model/arenas.md`):
//! the element buffer is `ck_rt_alloc`'d in the actor arena and reclaimed
//! wholesale, elements stored contiguously at `i * stride` (stride = the element
//! type's width). An index-read loads at `buffer + i * stride`. This asserts, via
//! the meta stream, that every index-read assert PASSES:
//!   - `list_indexes` — `[10, 20, 30][0] == 10`, `[10, 20, 30][2] == 30`;
//!   - `list_of_records_projects` — `[Point { x: 1, y: 2 }][0].y == 2` (index a
//!     list of records, then project the element's field).
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `variants_run.rs`.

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

/// Running `lists` under `ckc test` passes every index-read assert: each list
/// literal builds its arena buffer, each element is stored at its stride offset,
/// and `xs[i]` (incl. `xs[0].field` on a list of records) reads it back — so the
/// suite exits `0` and the stream carries the two tests' passing observations
/// with no failing one.
#[test]
fn list_index_reads_pass_under_ckc_test() {
    let name = unique_name("ck-lists");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("lists");

    // Every test passes, so `ckc test` exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "all list tests pass, so the suite exits 0");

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
        started.contains(&"list_indexes") && started.contains(&"list_of_records_projects"),
        "both list test fns started, got {started:?}"
    );

    // Every soft-assert observation passed — the index-reads matched.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: true, .. })),
        "a passing index-read observation must be present in {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: false, .. })),
        "no list assert may fail, got {events:?}"
    );

    // The list-of-records test ran to completion (indexed element's field
    // projected back).
    let field_test_passed = events.iter().any(
        |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "list_of_records_projects"),
    );
    assert!(
        field_test_passed,
        "the list-of-records field test must pass (xs[0].field), got {events:?}"
    );

    // The harness reconciles the same verdict off the stream: 2 passed, 0 failed.
    let report = reconcile(&events);
    assert_eq!(report.passed_count(), 2, "both tests passed");
    assert_eq!(report.failed_count(), 0, "no test failed");

    drop(guard);
}

/// Poll the bind-mount until the stream has decoded, or a generous deadline
/// elapses. The two tests emit 2 `TestStarted` + 3 `AssertEvaluated` (two + one)
/// + 2 verdicts = 7 records; wait for at least 7.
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

// -- harness (mirrors variants_run.rs) ---------------------------------------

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
