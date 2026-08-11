//! The **stdlib front-end memo**'s gate (`ck_driver::matcher_eval`).
//!
//! The stdlib artifact — the matcher harness, the settled `LiteralClaims` table,
//! and the loaded closure — is a pure function of the stdlib sources, yet a
//! process that compiles N projects used to rebuild it N times (the corpus
//! harness runs ~113 in one). It is now memoized in-process, keyed on
//! `(stdlib_root, ck_load::unit_fingerprint(stdlib_root))`.
//!
//! Keying on the path *alone* would have been a staleness bug waiting for its
//! first author: a process that edits a stdlib file between two compiles would
//! be handed the pre-edit parse and would diagnose a file that no longer exists
//! on disk. This suite is the proof that it does not — the invalidation test is
//! the reason the key carries a content fingerprint at all.
//!
//! Per owner decision the gate is the **unit-test layer only** (`cargo test`):
//! no pre-commit hook, no CI rule.
//!
//! Every assertion here reads the process-global memo and its build counter, so
//! the tests take [`gate`] to serialize — `cargo test` runs a binary's tests on
//! parallel threads, and two interleaved compiles would make a counter delta
//! meaningless.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use ck_diag::Diagnostic;
use ck_driver::app::closure_diagnostics;
use ck_driver::matcher_eval::stdlib_artifact_builds;

/// Serializes the tests in this binary: the memo and its build counter are
/// process-global, so a delta is only meaningful under exclusive access.
static GATE: Mutex<()> = Mutex::new(());

/// Take the [`GATE`]. A poisoned lock is not propagated — one failing test must
/// not turn its siblings into cascade failures that hide their own verdict.
fn gate() -> MutexGuard<'static, ()> {
    GATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The repo root, four parents up from `crates/ck_driver`.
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

/// A throw-away copy of the live stdlib **and** a tiny app that calls into it,
/// under a process-unique temp root. The repo's own `tests/corpus/stdlib` is
/// never mutated: every edit in this suite lands on a copy that vanishes on
/// drop.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    /// Copy `tests/corpus/stdlib` and `tests/corpus/helloWorld` into a fresh
    /// process-unique temp root. `tag` keeps two live scratches apart (and, with
    /// them, their memo entries — the key is the root path).
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .expect("system time after epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ck-stdlib-memo-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let repo = repo_root();
        // The stdlib is a library and stays in the read tree; `helloWorld` is
        // resolved by name because it lives in the run tree.
        copy_tree(
            &repo.join("tests").join("corpus").join("stdlib"),
            &root.join("stdlib"),
        );
        copy_tree(
            &ck_cktest::corpus_app_dir(&repo, "helloWorld"),
            &root.join("app"),
        );
        Self { root }
    }

    fn stdlib(&self) -> PathBuf {
        self.root.join("stdlib")
    }

    fn app(&self) -> PathBuf {
        self.root.join("app")
    }

    /// The app's front-end diagnostics against this scratch's stdlib — the same
    /// entry the corpus `trap.md` harness drives, and the one the memo sits
    /// under.
    fn diagnostics(&self) -> Vec<(PathBuf, String, Vec<Diagnostic>)> {
        closure_diagnostics(&self.app(), &self.stdlib())
    }

    /// Rename `Log::info` in this scratch's stdlib. The app calls `Log::info`,
    /// so a compiler that still reads the pre-edit stdlib stays clean while one
    /// that re-reads raises `E0301` — the observable that separates a live memo
    /// from a stale one.
    fn rename_log_info(&self) {
        let path = self.stdlib().join("Log.ck");
        let text = std::fs::read_to_string(&path).expect("read the scratch `Log.ck`");
        let edited = text.replacen("fn info(", "fn renamedInfo(", 1);
        assert_ne!(text, edited, "`Log.ck` still declares `fn info(`");
        std::fs::write(&path, edited).expect("write the edited `Log.ck`");
    }

    /// Put `Log::info` back, restoring byte-for-byte the content the scratch
    /// started with.
    fn restore_log_info(&self) {
        let path = self.stdlib().join("Log.ck");
        let text = std::fs::read_to_string(&path).expect("read the scratch `Log.ck`");
        std::fs::write(&path, text.replacen("fn renamedInfo(", "fn info(", 1))
            .expect("write the restored `Log.ck`");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Recursively copy `from` to `to`.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create the scratch directory");
    for entry in std::fs::read_dir(from).expect("list the source tree") {
        let entry = entry.expect("read a source entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("entry file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy a source file");
        }
    }
}

/// Compile `scratch` until its stdlib artifact is **resident**: the memo stores
/// a key on its first sighting and the artifact only on its second, so a copy
/// exists from the third compile onward. Returns nothing — callers read the
/// build counter for themselves after this point.
fn warm(scratch: &Scratch) {
    let _ = scratch.diagnostics();
    let _ = scratch.diagnostics();
}

/// A stable, comparable rendering of a whole closure's diagnostics: every
/// app-owned file with its every `code`, `message` and span. What "the memo is
/// invisible" is measured against.
fn summary(diags: &[(PathBuf, String, Vec<Diagnostic>)]) -> String {
    let mut out = String::new();
    for (path, _src, file_diags) in diags {
        for d in file_diags {
            let _ = writeln!(
                out,
                "{}: {} {} @{:?}",
                path.display(),
                d.code,
                d.message,
                d.span
            );
        }
    }
    out
}

/// **The headline gate.** A stdlib edit *within one process* must invalidate:
/// the next compile sees the new bytes, not the memoized parse of the old ones.
/// The edit lands while the artifact is genuinely resident (see [`warm`]), so a
/// path-only key would be caught here rather than passing for lack of a cache.
/// Restoring the file restores the clean compile, so the key tracks content in
/// both directions rather than merely counting edits.
#[test]
fn a_stdlib_edit_within_one_process_invalidates_the_memo() {
    let _gate = gate();
    let scratch = Scratch::new("edit");
    warm(&scratch);
    let base = stdlib_artifact_builds();

    assert!(
        summary(&scratch.diagnostics()).is_empty(),
        "the pristine stdlib copy compiles the app clean"
    );
    assert_eq!(
        stdlib_artifact_builds(),
        base,
        "the warmed artifact is resident, so this compile is a memo hit"
    );

    scratch.rename_log_info();
    let edited = summary(&scratch.diagnostics());
    assert_eq!(
        stdlib_artifact_builds(),
        base + 1,
        "the edit changed the fingerprint, so the resident artifact was NOT reused"
    );
    assert!(
        edited.contains("E0301"),
        "the compiler must SEE the edit — expected `cannot find info in effect Log`, got {edited:?}"
    );

    scratch.restore_log_info();
    assert!(
        summary(&scratch.diagnostics()).is_empty(),
        "restoring the bytes restores the clean compile"
    );
    assert_eq!(
        stdlib_artifact_builds(),
        base + 2,
        "the restored content is a distinct fingerprint again, hence another build"
    );
}

/// The memo is **invisible**: a hit produces exactly the diagnostics a rebuild
/// produces. Measured over an edited stdlib so the comparison is against a
/// non-empty surface — two empty vectors would agree for the wrong reason.
#[test]
fn a_memo_hit_yields_the_same_diagnostics_as_a_rebuild() {
    let _gate = gate();
    let scratch = Scratch::new("invisible");
    scratch.rename_log_info();

    let base = stdlib_artifact_builds();
    let rebuilt = summary(&scratch.diagnostics());
    assert_eq!(
        stdlib_artifact_builds(),
        base + 1,
        "the first sighting of a root builds and stores only the key"
    );
    let rebuilt_again = summary(&scratch.diagnostics());
    assert_eq!(
        stdlib_artifact_builds(),
        base + 2,
        "the second sighting builds too — and now stores the artifact"
    );
    let memoized = summary(&scratch.diagnostics());
    assert_eq!(
        stdlib_artifact_builds(),
        base + 2,
        "the third compile of an unchanged stdlib is read back from the memo"
    );

    assert!(
        !rebuilt.is_empty(),
        "the edited stdlib really does produce diagnostics to compare"
    );
    assert_eq!(
        rebuilt, rebuilt_again,
        "two rebuilds of one tree agree (the control)"
    );
    assert_eq!(
        rebuilt, memoized,
        "a memo hit and a rebuild are the same compile"
    );
}

/// A root compiled **once** stores no copy. This is the admission rule, and it
/// is what keeps a single-compile process (`ckc check <app>`, `ckc run <app>`)
/// paying only the fingerprint: the resident copy costs a deep clone of the
/// parsed stdlib, and a memo nothing will read is not worth one.
#[test]
fn a_root_seen_once_is_not_yet_worth_a_copy() {
    let _gate = gate();
    let scratch = Scratch::new("admission");
    let base = stdlib_artifact_builds();

    let _ = scratch.diagnostics();
    let _ = scratch.diagnostics();
    assert_eq!(
        stdlib_artifact_builds(),
        base + 2,
        "the first sighting records the key only, so the second still builds"
    );
    let _ = scratch.diagnostics();
    assert_eq!(
        stdlib_artifact_builds(),
        base + 2,
        "…and from the third compile on, the artifact is resident"
    );
}

/// The memo is **bounded at two entries**, most-recently-used first: keyed on
/// content, an unbounded memo would accumulate one artifact per stdlib revision
/// in a long-lived process. Two is what the real access pattern needs — a
/// harness compiling against the repo stdlib *and* a temporary copy keeps both
/// live. A third root evicts the least-recently-used one, not the newest.
#[test]
fn the_memo_holds_two_roots_and_evicts_the_least_recently_used() {
    let _gate = gate();
    let (a, b, c) = (
        Scratch::new("bound-a"),
        Scratch::new("bound-b"),
        Scratch::new("bound-c"),
    );
    warm(&a);
    warm(&b);

    let n = stdlib_artifact_builds();
    let _ = a.diagnostics();
    assert_eq!(
        stdlib_artifact_builds(),
        n,
        "two roots fit: `a` is still resident after `b` landed"
    );

    warm(&c); // takes the second slot, evicting `b` — the least recently used
    let n = stdlib_artifact_builds();
    let _ = a.diagnostics();
    assert_eq!(
        stdlib_artifact_builds(),
        n,
        "`a` was promoted on its last hit, so the third root did not evict it"
    );

    let n = stdlib_artifact_builds();
    let _ = b.diagnostics();
    assert_eq!(
        stdlib_artifact_builds(),
        n + 1,
        "`b` was the least recently used and was evicted — it rebuilds"
    );
}
