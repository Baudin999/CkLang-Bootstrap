//! The **shared test-object emission** gate (P2.6, `docs/impl/runtime/R6-mocked-effects.md`):
//! `ckc test` on the real `tests/corpus/mock_two_tests` app, whose TWO `test fn`s
//! both call the SAME user fn `store`, which calls the SAME mock op `Bag::record`
//! that mutates a `List<Int>` state field — the greeter shape (two `Log` tests
//! both calling `greet` → `Log::info`).
//!
//! Before the fix each test emitted its own copy of the shared code + region, so
//! two tests collided on one symbol — `Duplicate definition of identifier:
//! ck_user_fn_<id>` (the shared `store`) or `ck_mock_state_<id>` (the shared
//! region) — and Cranelift rejected the one test object. Now the shared user fn,
//! the shared mock op, and the effect's region are each emitted ONCE for the whole
//! object; each test re-inits the region at its own (sequential) entry, so — per
//! `docs/effects.md` "state is fresh per test invocation" — state is isolated.
//!
//! Two properties, both proven on the meta stream:
//!   (1) **shared-code / duplicate-symbol** — both `TestPassed { test_name }` are
//!       present, so the object compiled and both tests ran (a duplicate symbol
//!       would have been a compile error before any run);
//!   (2) **isolation / cleanup** — `stores_one` stores `1` and asserts
//!       `b.xs[0] == 1`; `stores_two` stores `2` and asserts `b.xs[0] == 2`. If
//!       the two tests shared a region, whichever ran second would still see the
//!       other's element at index 0 and its assert would be `passed: false`. Both
//!       `AssertEvaluated { passed: true }` firing is the freshness proof.
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `mock_mutate_run.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::MetaEvent;

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running the `mock_two_tests` app under `ckc test` compiles and passes BOTH
/// tests, which share the user fn `store` + the mock op `Bag::record` + the `Bag`
/// region (no duplicate `ck_user_fn_*` / `ck_mock_state_*` symbol), and proves
/// each test sees its OWN fresh mock state — `stores_one` reads `1` back at index
/// 0, `stores_two` reads `2` back at index 0.
#[test]
fn two_tests_sharing_an_effect_run_with_isolated_state() {
    let name = unique_name("ck-mock-two-tests");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("mock_two_tests");

    // Both tests pass, so the suite exits 0. Before the fix this never ran — the
    // object failed to compile with a duplicate `ck_user_fn_*` / `ck_mock_state_*`
    // symbol.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "both tests passed, so the suite exits 0");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // (1) Shared-code / duplicate-symbol gate: both tests ran to `TestPassed`.
    for test_name in ["stores_one", "stores_two"] {
        let passed = events
            .iter()
            .any(|e| matches!(e, MetaEvent::TestPassed { test_name: t, .. } if t == test_name));
        assert!(
            passed,
            "`{test_name}` must emit `TestPassed`, got {events:?}"
        );
    }

    // (2) Isolation / cleanup gate: each test sees ONLY its own store at index
    // 0. A shared/bled region would flip one of these to `passed: false`.
    for hint in [
        "test one sees its own store at index 0",
        "test two sees a fresh region, its own store at index 0",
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

/// Poll the bind-mount until both tests' records (each: start + one assert +
/// verdict, so six total) have decoded, or a generous deadline elapses.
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

// -- harness (mirrors mock_mutate_run.rs) ------------------------------------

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
