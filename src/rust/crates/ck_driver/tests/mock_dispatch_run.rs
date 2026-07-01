//! The **effect → bundled-mock dispatch** gate (slice E2,
//! `docs/impl/runtime/R6-mocked-effects.md`): `ckc test` on the real
//! `tests/corpus/mock_dispatch` app, whose one `test fn` takes an effect
//! (`Beacon`) as a parameter and (transitively) calls its operation.
//!
//! `Beacon` has **no** production provider, so the interface call
//! `Beacon::ping()` would be `E0503` (no provider) in a normal run. Under
//! `ckc test`, the effect parameter routes `Beacon::ping` to the effect's
//! bundled `test { }` mock (`docs/effects.md` · "Mocks as parameters"); the
//! mock's body is a single soft `Assert::check(true, "beacon mock dispatched")`.
//! So the load-bearing proof is on the meta stream:
//!   (a) the test emits `TestPassed { test_name: "ping_dispatches" }` — it ran
//!       and passed (an unresolved provider would have been a compile error, not
//!       a pass), and
//!   (b) an `AssertEvaluated { passed: true, hint: "beacon mock dispatched" }`
//!       is present — that hint text lives *only inside the mock's `fn ping`*, so
//!       its presence proves `Beacon::ping` dispatched to the mock.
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

use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running the `mock_dispatch` app under `ckc test` passes its one test by
/// dispatching the effect-parameter op to the bundled `test { }` mock — the
/// mock's soft assert fires, proving the mechanism reached it.
#[test]
fn effect_op_dispatches_to_bundled_mock_under_ckc_test() {
    let name = unique_name("ck-mock-dispatch");
    let guard = Teardown::new(&name);
    let project = repo_root()
        .join("tests")
        .join("corpus")
        .join("mock_dispatch");

    // The single test passes (the mock's `Assert::check(true, …)` holds), so the
    // suite exits 0 — no failed tests.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "the one test passed, so the suite exits 0");

    let events = read_stream(&work_dir_for(&name).join(META_STREAM_FILE));

    // The test ran and passed — an unresolved `Beacon` provider would have been a
    // compile error before any run, so a `TestPassed` here is itself the E2 proof.
    let passed = events.iter().any(
        |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "ping_dispatches"),
    );
    assert!(
        passed,
        "`ping_dispatches` must emit `TestPassed`, got {events:?}"
    );

    // The mock actually ran: its soft assert — whose hint text lives only inside
    // the bundled `fn ping` — is present and holds. This is the dispatch proof.
    let mock_fired = events.iter().any(|e| {
        matches!(
            e,
            MetaEvent::AssertEvaluated { passed: true, hint: Some(hint), .. }
                if hint == "beacon mock dispatched"
        )
    });
    assert!(
        mock_fired,
        "the mock's `AssertEvaluated {{ passed: true, hint: \"beacon mock dispatched\" }}` \
         must be present (Beacon::ping dispatched to the mock), got {events:?}"
    );

    drop(guard);
}

/// Poll the bind-mount until the three-record stream (start + assert + verdict)
/// has decoded, or a generous deadline elapses.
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
