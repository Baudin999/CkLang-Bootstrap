//! The `ckc test` gate — the whole test path end-to-end through the real
//! binary: discover the app's `test fn`s by declaration kind, lower each body,
//! emit ONE freestanding object driven by the CkLang test floor
//! (`tests/corpus/stdlib/Test.ck`), link it, run it in the container, and
//! reconcile the meta stream it wrote into a report (`docs/testing.md`).
//!
//! **This gate is the runner's proof of life.** `Test::run_one` dispatches each
//! compiled body through `Floor::call_indirect`, so the first case pairs a `test
//! fn` whose predicate HOLDS with one whose predicate is deliberately FALSE and
//! demands they be told apart: the true one reports `ok`, the false one reports
//! `FAILED` *with its predicate text*, and the process exits non-zero. Those
//! three facts together are what a vacuous runner cannot fake — a suite that
//! never executes a body reports both as `ok` and would fail here immediately.
//! (Slice 1's vacuity banner and its `BODIES_ARE_DISPATCHED` constant are
//! deleted; this gate replaces them.) The capability twin is
//! `tests/capability/a_false_test_predicate_fails_the_suite.cktest`.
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
mod Main

fn main() -> Int { 0 }

test fn a_true_predicate() -> Unit effect Assert {
  Assert::check(1 + 1 == 2, \"one plus one is two\")
}

test fn a_deliberately_false_predicate() -> Unit effect Assert {
  Assert::check(1 == 2, \"this predicate is false on purpose\")
}
";

/// An app with a `fn main` and no `test fn` at all — `ckc test` has nothing to
/// run and must say so rather than emit an empty green suite.
const NO_TESTS: &str = "mod Main\n\nfn main() -> Int { 0 }\n";

/// An app whose single `test fn` holds — the exit-0 half of the suite verdict.
const ALL_PASSING: &str = "\
mod Main

fn main() -> Int { 0 }

test fn a_holding_predicate() -> Unit effect Assert {
  Assert::check(2 + 2 == 4, \"two plus two is four\")
}
";

/// Both `test fn`s are discovered, named, and reported in declaration order —
/// and their bodies RAN, so the two are told apart by what they asserted.
#[test]
fn both_test_fns_are_discovered_and_their_bodies_decide_the_verdicts() {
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

    // The bodies ran: the holding predicate passes, the false one fails. A
    // runner that dispatched nothing would report BOTH as `ok`.
    assert!(
        report.contains("a_true_predicate ... ok"),
        "a holding predicate must pass:\n{report}"
    );
    assert!(
        report.contains("a_deliberately_false_predicate ... FAILED"),
        "a false predicate must fail — its body was executed:\n{report}"
    );
    // The failure carries the assert's own predicate text and hint, recovered
    // from the source at the call site: evidence the assert itself was reached,
    // not merely that a verdict was synthesized.
    assert!(
        report.contains("1 == 2 — this predicate is false on purpose"),
        "the failed assert must report its predicate and hint:\n{report}"
    );
    assert!(
        report.contains("test result: FAILED. 1 passed; 1 failed"),
        "the summary counts both outcomes:\n{report}"
    );
    assert!(
        !report.contains("VACUOUS"),
        "the vacuity vocabulary died with the dispatch slice:\n{report}"
    );
    assert_ne!(
        exit, 0,
        "a suite with a failing test never exits 0:\n{report}"
    );
    drop(guard);
}

/// The other half of the binary suite verdict: an app whose every `test fn`
/// holds exits `0` and reads `ok`. Paired with the case above, the two pin that
/// the exit code tracks the BODIES — a runner stuck on either answer fails one
/// of them.
#[test]
fn an_all_passing_suite_exits_zero() {
    let key = unique_key();
    let guard = Teardown::new(&key);
    let project = write_project(ALL_PASSING);

    let (exit, stdout, stderr) = run_ck_test(&key, &project);
    let report = String::from_utf8_lossy(&stdout).into_owned();
    assert!(
        report.contains("test result: ok. 1 passed; 0 failed"),
        "a wholly passing suite reads `ok`:\n{report}{stderr}"
    );
    assert_eq!(exit, 0, "a wholly passing suite exits 0:\n{report}{stderr}");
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

/// Write a single `Main.ck` into a fresh per-call temp project directory.
fn write_project(source: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-testcmd-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create project temp dir");
    std::fs::write(dir.join("Main.ck"), source).expect("write Main.ck");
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
