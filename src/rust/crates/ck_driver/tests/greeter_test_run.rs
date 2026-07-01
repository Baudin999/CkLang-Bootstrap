//! The **greeter integration** gate (slice E5, `docs/impl/runtime/R6-mocked-effects.md`
//! — the Phase 2 Definition of Done): `ckc test` on the real
//! `tests/corpus/greeter` app, whose one `test fn` takes the stdlib `Log` effect
//! whose bundled `test { }` mock records each line as a `LogLine { level, message }`
//! record in a `List<LogLine>` state field.
//!
//! `Log` has **no** production provider bound under test, so `Log::info(...)`
//! routes to the bundled mock (E2). E5 makes the greeter's *real* mock work:
//!   (1) **parameterised mock ops** — `fn info(msg: String)` threads the effect
//!       call's argument (`"Hi, " + "Vincent"` → `"Hi, Vincent"`) into `msg`;
//!   (2) **record-element read-back off a region list** — `l.entries[0].message`
//!       (a `String` field, compared with `String ==`, P2.5) and
//!       `l.entries[0].level` (a variant field, compared with `== Log::LogLevel::Info`,
//!       P2.3 tag compare) project fields of the `LogLine` record appended to the
//!       mock's owned `List<LogLine>`.
//!
//! The load-bearing proof is on the meta stream:
//!   (a) `TestPassed { test_name: "greet_uses_the_name" }` — it ran and passed, and
//!   (b) two `AssertEvaluated { passed: true }` with the greeter's hints —
//!       `"greets the given name"` (`l.entries[0].message == "Hi, Vincent"`) and
//!       `"greeting is logged at Info level"` (`l.entries[0].level == Log::LogLevel::Info`).
//!       A broken argument-thread / record layout / read-back would flip one of
//!       these to `passed: false`.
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

/// Running the `greeter` app under `ckc test` passes its one test:
/// `greet("Vincent")` calls `Log::info("Hi, " + name)`, which dispatches to the
/// bundled `Log` mock's `fn info(msg)` (E5 parameter thread), appending a
/// `LogLine { level: Info, message: "Hi, Vincent" }` to the mock's owned
/// `List<LogLine>`; the test then reads both record fields back
/// (`l.entries[0].message` / `.level`) and both asserts hold.
#[test]
fn greeter_uses_the_name_passes_under_ckc_test() {
    let name = unique_name("ck-greeter-test");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("greeter");

    // Both asserts hold, so the one test passes and the suite exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "the one test passed, so the suite exits 0");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // The test ran and passed — an unresolved `Log` provider would have been a
    // compile error before any run, so a `TestPassed` here is itself proof the
    // mock dispatch + parameterised op + record read-back all wired up.
    let passed = events.iter().any(|e| {
        matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "greet_uses_the_name")
    });
    assert!(
        passed,
        "`greet_uses_the_name` must emit `TestPassed`, got {events:?}"
    );

    // Both record fields read back correctly: the greeted message and the level.
    for hint in ["greets the given name", "greeting is logged at Info level"] {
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
