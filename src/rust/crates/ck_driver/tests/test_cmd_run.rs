//! The `ckc test` gate — the whole test path end-to-end through the real
//! binary: discover the app's `test fn`s by declaration kind, lower each body,
//! emit ONE freestanding object driven by the CkLang test floor
//! (`tests/corpus/stdlib/Test.ck`), link it, run it in the container, and
//! reconcile the meta stream it wrote into a report (`docs/testing.md`).
//!
//! **This gate is written around a defect, deliberately.** `Test::run_one`'s
//! call *through* the compiled body's address is staged until the genuine
//! `intrinsic.call_indirect` floor opcode lands, so no test body executes and
//! every discovered test reports passed regardless of what it asserts. The
//! first case therefore declares a `test fn` whose predicate is FALSE and
//! asserts that the runner (a) still reports it `ok` — the honest record of
//! today's behaviour, matching
//! `tests/capability/a_discovered_test_verdict_is_vacuous.cktest` — and
//! (b) refuses to let that read as a pass: the vacuous banner is printed and
//! the process exits non-zero.
//!
//! When the dispatch lands, `harness::BODIES_ARE_DISPATCHED` flips and this
//! file fails loudly in three places at once, which is the point: the runner
//! cannot quietly become trustworthy, nor quietly stay untrustworthy.
//!
//! Docker is a hard requirement (as for every `*_run.rs` gate); a
//! process-unique work key plus a `Drop` guard keep it parallel-safe.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

mod common;

use common::ck_binary;

/// An app declaring two `test fn`s — one whose predicate holds, one whose
/// predicate is deliberately FALSE. Both are discovered by KIND (`test fn`), and
/// nothing about their names matters.
const TWO_TESTS: &str = "\
mod App

fn main() -> Int { 0 }

test fn a_true_predicate() -> Unit {
  Assert::check(1 + 1 == 2, \"one plus one is two\")
}

test fn a_deliberately_false_predicate() -> Unit {
  Assert::check(1 == 2, \"this predicate is false on purpose\")
}
";

/// An app with a `fn main` and no `test fn` at all — `ckc test` has nothing to
/// run and must say so rather than emit an empty green suite.
const NO_TESTS: &str = "mod App\n\nfn main() -> Int { 0 }\n";

/// Both `test fn`s are discovered, named, and reported — and the run is marked
/// vacuous and exits non-zero, because no body executed.
#[test]
fn both_test_fns_are_discovered_and_the_run_is_marked_vacuous() {
    let key = unique_key();
    let guard = Teardown::new(&key);
    let project = write_project(TWO_TESTS);

    let (exit, stdout, stderr) = run_ck_test(&key, &project);
    let report = String::from_utf8_lossy(&stdout).into_owned();

    // Discovery: both names reach the report, in declaration order.
    let first = report
        .find("a_true_predicate")
        .unwrap_or_else(|| panic!("the first test is missing from the report:\n{report}{stderr}"));
    let second = report
        .find("a_deliberately_false_predicate")
        .unwrap_or_else(|| panic!("the second test is missing from the report:\n{report}{stderr}"));
    assert!(
        first < second,
        "tests are reported in declaration order:\n{report}"
    );

    if ck_driver::harness::BODIES_ARE_DISPATCHED {
        // The dispatch landed: the false predicate MUST now fail, and the
        // vacuous machinery must be gone. Update this gate with that slice.
        assert!(
            report.contains("a_deliberately_false_predicate ... FAILED"),
            "with bodies dispatched a false predicate must fail:\n{report}"
        );
        assert!(
            !report.contains("VACUOUS"),
            "the vacuous banner must be deleted with the dispatch slice:\n{report}"
        );
    } else {
        // Today: the body never ran, so the floor's failed flag is 0 and even
        // the false predicate reports `ok`. That is the defect; these three
        // assertions are what stop it from reading as a pass.
        assert!(
            report.contains("a_deliberately_false_predicate ... ok"),
            "today a false predicate is not evaluated at all:\n{report}"
        );
        assert!(
            report.contains("NO TEST BODY WAS EXECUTED"),
            "the vacuous banner must lead the report:\n{report}"
        );
        assert!(
            report.contains("test result: VACUOUS"),
            "the summary must not read `ok`:\n{report}"
        );
        assert_ne!(
            exit, 0,
            "a suite whose bodies never ran must never exit 0:\n{report}"
        );
    }
    drop(guard);
}

/// An app with no `test fn` is an honest error, not an empty green suite.
#[test]
fn an_app_with_no_test_fn_is_refused() {
    let key = unique_key();
    let guard = Teardown::new(&key);
    let project = write_project(NO_TESTS);

    let (exit, stdout, stderr) = run_ck_test(&key, &project);
    assert_ne!(exit, 0, "no `test fn` to run is a failure");
    assert!(
        stderr.contains("no `test fn`"),
        "the error must name what is missing; stderr was:\n{stderr}\nstdout:\n{}",
        String::from_utf8_lossy(&stdout)
    );
    drop(guard);
}

// -- harness -----------------------------------------------------------------

/// `ckc --container <shared> --work <key> test <dir> --stdlib <repo stdlib>`,
/// returning `(exit_code, stdout_bytes, stderr_string)`.
fn run_ck_test(key: &str, dir: &Path) -> (i32, Vec<u8>, String) {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let output = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
            key,
            "test",
        ])
        .arg(dir)
        .arg("--stdlib")
        .arg(&stdlib)
        .output()
        .expect("spawn the `ckc` binary");
    (
        output
            .status
            .code()
            .expect("`ckc` exited with a status code"),
        output.stdout,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Removes this run's work subdir on drop. The shared container persists across
/// gates (many share it), so teardown only reclaims this run's per-run state.
struct Teardown {
    key: String,
}

impl Teardown {
    fn new(key: &str) -> Self {
        Self {
            key: key.to_owned(),
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(ck_driver::run::work_dir_for(
            &self.key,
        )));
    }
}

/// A process-unique work key so concurrent gates never contend.
fn unique_key() -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("ck-testcmd-{}-{seq}", std::process::id())
}

/// Write a single `App.ck` into a fresh per-call temp project directory.
fn write_project(source: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-testcmd-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    std::fs::write(dir.join("App.ck"), source).expect("write App.ck");
    dir
}

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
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
