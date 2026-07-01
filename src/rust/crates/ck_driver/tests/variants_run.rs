//! The **bare-variant `data`** gate (slice P2.3): `ckc test` on the real
//! `tests/corpus/variants` app, whose `test fn`s construct, compare, and embed
//! bare (no-payload) variant values.
//!
//! `data` is sugar over records + or-unions, and a bare variant takes the max of
//! its cases — with every case empty, just a small integer **tag** (its 0-based
//! declaration index, `docs/impl/memory-model/arenas.md`). So a variant value
//! *is* its tag: construction is `iconst(tag)`, equality is an integer compare of
//! tags, and a variant record field embeds the one tag word. This asserts, via
//! the meta stream, that every variant assert PASSES:
//!   - `variants_compare_by_tag` — `Color::Red == Color::Red`, `Blue == Blue`;
//!   - `variant_field_projects_and_shifts` — a `Marker { color, n }` projects the
//!     variant field back to `Color::Green` and reads the trailing `Int` past the
//!     one-word tag.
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

use ck_rt::MetaEvent;

use ck_driver::harness::reconcile;
use ck_driver::meta::{META_STREAM_FILE, StreamReader};
use ck_driver::run::work_dir_for;

/// Running `variants` under `ckc test` passes every bare-variant assert: each
/// variant is lowered to its tag, compared as an integer, and (as a record
/// field) embedded and projected back — so the suite exits `0` and the stream
/// carries the two tests' passing observations with no failing one.
#[test]
fn bare_variants_compare_by_tag_under_ckc_test() {
    let name = unique_name("ck-variants");
    let guard = Teardown::new(&name);
    let project = repo_root().join("tests").join("corpus").join("variants");

    // Every test passes, so `ckc test` exits 0.
    let exit = run_ck(&name, &project);
    assert_eq!(exit, 0, "all variant tests pass, so the suite exits 0");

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
        started.contains(&"variants_compare_by_tag")
            && started.contains(&"variant_field_projects_and_shifts"),
        "both variant test fns started, got {started:?}"
    );

    // Every soft-assert observation passed — the variant tags matched.
    assert!(
        events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: true, .. })),
        "a passing variant observation must be present in {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MetaEvent::AssertEvaluated { passed: false, .. })),
        "no variant assert may fail, got {events:?}"
    );

    // The variant-record-field test ran to completion (projected variant matched
    // and the trailing `Int` read back past the tag).
    let field_test_passed = events.iter().any(
        |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "variant_field_projects_and_shifts"),
    );
    assert!(
        field_test_passed,
        "the variant-field test must pass (Int read back past the tag), got {events:?}"
    );

    // The harness reconciles the same verdict off the stream: 2 passed, 0 failed.
    let report = reconcile(&events);
    assert_eq!(report.passed_count(), 2, "both tests passed");
    assert_eq!(report.failed_count(), 0, "no test failed");

    drop(guard);
}

/// Poll the bind-mount until the seven-record stream has decoded, or a generous
/// deadline elapses. The two tests emit 2 `TestStarted` + 3 `AssertEvaluated`
/// (two asserts + two) + 2 verdicts = 8 records; wait for at least 8.
fn read_stream(path: &Path) -> Vec<MetaEvent> {
    let mut reader = StreamReader::new(path);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 8 || Instant::now() >= deadline {
            return events;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

// -- harness (mirrors record_fields_run.rs) ----------------------------------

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
