//! The **exact user scenario** for the P2.6 shared-emission fix
//! (`docs/impl/runtime/R6-mocked-effects.md`): `ckc test` on the real
//! `tests/corpus/greeter_two_tests` app — the greeter with TWO `Log` `test fn`s.
//!
//! Both tests call the SAME user fn `greet`, which calls the SAME effect op
//! `Log::info`, routed by the bundled stdlib `Log` mock to `fn info(msg)` —
//! appending a `LogLine` to the mock's owned `List<LogLine>` state. Before the fix
//! each test re-emitted `greet` (`ck_user_fn_<id>`) and the `Log` region
//! (`ck_mock_state_<id>`) into the one object, so Cranelift rejected it with
//! `Duplicate definition of identifier: ...` (the crash the coordinator reported).
//! Now the shared user fn, mock op, and region are emitted once, and each test
//! re-inits the region at its own (sequential) entry — fresh state per invocation.
//!
//! Proven on the meta stream:
//!   (1) **shared-code / duplicate-symbol** — both `TestPassed { test_name }`
//!       (`greet_uses_the_name`, `greet_uses_the_name2`) fire, so the object
//!       compiled and both tests ran;
//!   (2) **isolation** — `greet_uses_the_name` reads `entries[0].message ==
//!       "Hi, Vincent"`; `greet_uses_the_name2` greets "Ada" and reads
//!       `entries[0].message == "Hi, Ada"`. A bled region would leave "Hi,
//!       Vincent" at index 0 and flip the second assert to `passed: false`.
//!
//! Docker is a hard requirement (the tests run inside the `ckc` container), so
//! this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
//! keep it parallel-safe and leak-free — mirroring `greeter_test_run.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ck_rt::MetaEvent;

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running `greeter_two_tests` under `ckc test` compiles and passes BOTH `Log`
/// tests, which share `greet` + `Log::info` + the `Log` region, and proves each
/// sees its OWN fresh mock state — the first reads "Hi, Vincent" back, the second
/// "Hi, Ada".
#[test]
fn two_log_tests_share_greet_and_run_isolated() {
    let name = unique_name("ck-greeter-two-tests");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("greeter_two_tests");

    // Both tests pass, so the suite exits 0. Before the fix this never ran — the
    // object failed to compile with a duplicate `ck_user_fn_*` / `ck_mock_state_*`
    // symbol from the shared `greet` + `Log` region.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "both `Log` tests passed, so the suite exits 0");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // (1) Shared-code / duplicate-symbol gate: both tests ran to `TestPassed`.
    for test_name in ["greet_uses_the_name", "greet_uses_the_name2"] {
        let passed = events
            .iter()
            .any(|e| matches!(e, MetaEvent::TestPassed { test_name: t, .. } if t == test_name));
        assert!(
            passed,
            "`{test_name}` must emit `TestPassed`, got {events:?}"
        );
    }

    // (2) Isolation gate: each test reads ONLY its own captured line at index 0.
    // A shared/bled region would flip the second assert to `passed: false`.
    for hint in [
        "first test greets Vincent",
        "second test sees fresh state, greets Ada",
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

/// Poll the bind-mount until both tests' records have decoded (first test: start +
/// two asserts + verdict = 4; second: start + one assert + verdict = 3; seven
/// total), or a generous deadline elapses.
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

// -- harness (mirrors greeter_test_run.rs) -----------------------------------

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
