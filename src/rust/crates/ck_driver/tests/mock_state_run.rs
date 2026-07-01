//! The **mock-owned state region: allocate, initialize, READ** gate (slice E3,
//! `docs/impl/runtime/R6-mocked-effects.md`): `ckc test` on the real
//! `tests/corpus/mock_state` app, whose one `test fn` takes an effect (`Store`)
//! whose bundled `test { }` mock carries an initialized `state { }` block, read
//! (no mutation) both by the mock's own op body and by the test via `param.field`.
//!
//! `Store` has **no** production provider, so `Store::peek()` routes to the
//! bundled mock under `ckc test` (E2). E3 gives that mock a per-instance state
//! region, initialized from the `state { }` initializers (`count = 3`,
//! `items = [10, 20, 30]`) and readable:
//!   (i)   in the mock op body via a bare sibling ref (`count == 3`), and
//!   (ii)  in the test body via `param.field` (`s.count`, `s.items[0]`).
//!
//! The load-bearing proof is on the meta stream:
//!   (a) `TestPassed { test_name: "reads_mock_state" }` — it ran and passed, and
//!   (b) three `AssertEvaluated { passed: true }` with the hints that live at
//!       each read site — the op-fn's `"op reads scalar state"` (proof i, the
//!       region is initialized + readable from the op body), the test's
//!       `"test reads scalar state"` (proof ii, `s.count == 3`), and
//!       `"test reads list-state element"` (proof ii, `s.items[0] == 10`).
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `mock_dispatch_run.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::MetaEvent;

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running the `mock_state` app under `ckc test` passes its one test by reading
/// the bundled mock's initialized state region three ways — proving the region
/// exists, is initialized from the `state { }` initializers, and is readable via
/// a bare sibling ref (op body) and via `param.field` (test body).
#[test]
fn mock_state_region_initializes_and_reads_under_ckc_test() {
    let name = unique_name("ck-mock-state");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("mock_state");

    // All three asserts hold, so the one test passes and the suite exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "the one test passed, so the suite exits 0");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // The test ran and passed — an unresolved `Store` provider would have been a
    // compile error before any run, so a `TestPassed` here is itself the proof
    // the mock dispatch + state region wired up.
    let passed = events.iter().any(
        |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "reads_mock_state"),
    );
    assert!(
        passed,
        "`reads_mock_state` must emit `TestPassed`, got {events:?}"
    );

    // Each read site's hint is present and its assert holds: the op-body scalar
    // read, the test-body scalar read, and the test-body list-element read.
    for hint in [
        "op reads scalar state",
        "test reads scalar state",
        "test reads list-state element",
    ] {
        let fired = events.iter().any(|e| {
            matches!(
                e,
                MetaEvent::AssertEvaluated { passed: true, hint: Some(h), .. } if h == hint
            )
        });
        assert!(
            fired,
            "a passing `AssertEvaluated {{ hint: {hint:?} }}` must be present, got {events:?}"
        );
    }

    drop(guard);
}

/// Poll the bind-mount until the five-record stream (start + three asserts +
/// verdict) has decoded, or a generous deadline elapses.
fn read_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 5 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness (mirrors mock_dispatch_run.rs) ----------------------------------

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
