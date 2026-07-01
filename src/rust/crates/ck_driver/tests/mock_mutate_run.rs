//! The **mock-owned state MUTATION + `seed fn` execution** gate (slice E4,
//! `docs/impl/runtime/R6-mocked-effects.md`): `ckc test` on the real
//! `tests/corpus/mock_mutate` app, whose one `test fn` takes an effect (`Bag`)
//! whose bundled `test { }` mock **mutates** a `List<Int>` state field via
//! `.append` and clears it in a `seed fn`.
//!
//! `Bag` has **no** production provider, so `Bag::add()` routes to the bundled
//! mock under `ckc test` (E2). E4 adds the write side over E3's read-only region:
//!   (1) `.append(42)` / `.clear()` method-call sugar lowers to an in-place list
//!       mutation on the mock's owned `(ptr, len)` header;
//!   (2) `.append` grows the list from EMPTY (`xs: List<Int> = []`);
//!   (3) the `seed fn wipe` runs once at test entry (before the body), clearing
//!       the empty list — proof the seed executes and mutates the same region;
//!   (4) the two appended `42`s read back via `b.xs[0]` / `b.xs[1]`.
//!
//! The load-bearing proof is on the meta stream:
//!   (a) `TestPassed { test_name: "appends_twice" }` — it ran and passed, and
//!   (b) two `AssertEvaluated { passed: true }` with the read-back hints — the
//!       `"first append readable"` (`b.xs[0] == 42`) and `"second append
//!       readable"` (`b.xs[1] == 42`). A broken append / seed / header would flip
//!       one of these to `passed: false`.
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `mock_state_run.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::MetaEvent;

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running the `mock_mutate` app under `ckc test` passes its one test by
/// appending to the bundled mock's owned list twice (from empty), running the
/// `wipe` seed first, and reading both appended elements back — proving
/// method-call-sugar lowering, `.append` growth, `.clear` (via the seed), the
/// mutable `(ptr, len)` header, and read-back.
#[test]
fn mock_list_append_and_seed_run_under_ckc_test() {
    let name = unique_name("ck-mock-mutate");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("mock_mutate");

    // Both asserts hold, so the one test passes and the suite exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "the one test passed, so the suite exits 0");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // The test ran and passed — an unresolved `Bag` provider would have been a
    // compile error before any run, so a `TestPassed` here is itself proof the
    // mock dispatch + state mutation + seed execution wired up.
    let passed = events.iter().any(
        |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "appends_twice"),
    );
    assert!(
        passed,
        "`appends_twice` must emit `TestPassed`, got {events:?}"
    );

    // Each appended element reads back: the first and second `42`.
    for hint in ["first append readable", "second append readable"] {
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

/// Poll the bind-mount until the four-record stream (start + two asserts +
/// verdict) has decoded, or a generous deadline elapses.
fn read_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 4 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness (mirrors mock_state_run.rs) -------------------------------------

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
