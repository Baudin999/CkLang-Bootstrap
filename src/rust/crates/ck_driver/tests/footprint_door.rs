//! **The E0760 door** — `plan_determinism.md` §3 Stage U1, DET-2's retirement.
//!
//! An entry point whose composed footprint carries a component the compiler
//! cannot bound is a **check error** (CLAUDE.md §1 rule 1; owner rulings #13,
//! #15, #41). The policy, the carrier ledger and the reasoning live in
//! `ck_driver::door`; this file is what proves the door actually shuts.
//!
//! # Why these are not capability cells
//!
//! The matrix observes the **compile pipeline**: a cell that assembles an object
//! is reported by what it does when it runs, and the check cascade is consulted
//! only when the compile path already failed. Ruling #13 stages E0760 as a
//! CHECK error *while the build still links* — so an app this door refuses is
//! still, correctly, `runs: 42` to the matrix, and a `typecheck: E0760` cell
//! would be declaring something the matrix cannot observe.
//!
//! That is not a gap in the door; it is #13's staging being visible. The
//! matrix's own record of these apps is exactly right, and [`the staging
//! test`](check_refuses_while_the_build_still_links) pins BOTH halves so the
//! pair cannot drift apart. When #13's "then hard" step moves the door to the
//! build, these become ordinary `typecheck: E0760` cells and this file shrinks
//! to the carrier-downgrade tests.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

use common::{ck_binary, exit_code};

/// The repo root, four parents above this crate's manifest dir.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn stdlib() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// `ckc check <app>`, returning its exit code and stderr.
fn check(app: &Path) -> (i32, String) {
    let out = Command::new(ck_binary())
        .arg("check")
        .arg(app)
        .arg("--stdlib")
        .arg(stdlib())
        .output()
        .expect("spawn `ckc`");
    (
        exit_code(out.status, "ckc check"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn an_unbounded_run_entry_is_refused_at_check() {
    let (code, err) = check(&fixture("footprint_door_unbounded_run"));
    assert_eq!(code, 1, "the door refuses: {err}");
    assert!(err.contains("E0760"), "by code, not by prose: {err}");
    assert!(
        err.contains("`fn main`"),
        "naming the entry whose footprint has no proof: {err}"
    );
    assert!(
        err.contains("the program"),
        "and which program that entry is: {err}"
    );
    assert!(
        err.contains("un-instantiated generic parameter"),
        "carrying the ANALYSIS's own reason, never a category the diagnostic \
         invented: {err}"
    );
}

#[test]
fn an_unbounded_test_entry_is_refused_by_the_same_door() {
    // Ruling #41, in law: `ckc test` compiles a freestanding binary, so a test
    // binary is a program and one law means no test carve-out. This fixture's
    // `fn main` is CLEAN — only the `test fn` reaches the unbounded generic —
    // so a pass here cannot be the run entry firing.
    let (code, err) = check(&fixture("footprint_door_unbounded_test"));
    assert_eq!(code, 1, "the door refuses the test entry too: {err}");
    assert!(err.contains("E0760"), "{err}");
    assert!(
        err.contains("`test fn generic_call_has_no_bound`"),
        "naming the TEST entry, not `main`: {err}"
    );
    assert!(
        err.contains("the test binary"),
        "and telling the reader which of the directory's two programs has no \
         proof: {err}"
    );
    assert!(
        !err.contains("`fn main`"),
        "the bounded run entry is NOT refused — the door prices entries \
         individually, it does not condemn an app: {err}"
    );
}

#[test]
fn a_bounded_entry_passes() {
    // The negative. A gate that refuses everything proves nothing, and #13's
    // drive-to-0 is only meaningful if reaching zero means programs compile.
    let (code, err) = check(&fixture("footprint_door_bounded"));
    assert_eq!(code, 0, "a fully composed footprint is admitted: {err}");
    assert!(!err.contains("E0760"), "{err}");
}

#[test]
fn check_refuses_while_the_build_still_links() {
    // Ruling #13's staging, both halves in one test so they cannot drift: the
    // check door is armed NOW, and the build is NOT gated until the carrier
    // ledger reaches zero. If someone moves the door to the build early, this
    // fails and says which half moved.
    let app = fixture("footprint_door_unbounded_run");
    let (check_code, _) = check(&app);
    assert_eq!(check_code, 1, "the check door is armed");

    let work = format!("ck-door-{}", std::process::id());
    let out = Command::new(ck_binary())
        .args([
            "--container",
            ck_driver::container::TEST_CONTAINER,
            "--work",
        ])
        .arg(&work)
        .arg("run")
        .arg(&app)
        .arg("--stdlib")
        .arg(stdlib())
        .output()
        .expect("spawn `ckc`");
    let _ = std::fs::remove_dir_all(ck_driver::run::work_dir_for(&work));
    assert_eq!(
        exit_code(out.status, "ckc run"),
        42,
        "the build still links and runs during the migration (#13); when the \
         ledger hits 0 and the door goes hard, THIS is the assertion that \
         changes, deliberately and in its own commit"
    );
}

#[test]
fn a_listed_carrier_is_downgraded_not_refused() {
    // Ruling #41's per-app staging: `tests/corpus` is positive-only, and
    // `ml_othello` carries the WithMutTarget/MixedArmValues lower gaps. It must
    // still check clean, or the corpus contract breaks — and the justification
    // for that is `ck_driver::door::CARRIERS`, gated shrink-only by the
    // architecture suite.
    let app = repo_root().join("tests").join("corpus").join("ml_othello");
    let (code, err) = check(&app);
    assert_eq!(code, 0, "a listed carrier still checks clean: {err}");
    assert!(!err.contains("E0760"), "{err}");
    assert!(
        ck_driver::door::is_carrier(&app),
        "and it is clean BECAUSE it is listed — not because the door missed it"
    );
}

#[test]
fn every_carrier_is_a_real_app_that_actually_carries() {
    // Closed admission (clause 3) is only meaningful if the list cannot grow
    // stale entries: a carrier whose gap closed must be REMOVED, and a carrier
    // that never existed must never have been added. Each listed app must exist
    // in one of the corpus roots.
    let root = repo_root().join("tests");
    for c in ck_driver::door::CARRIERS {
        let in_corpus = root.join("corpus").join(c.app);
        let in_test_run = root.join("corpus_test_run").join(c.app);
        assert!(
            in_corpus.is_dir() || in_test_run.is_dir(),
            "carrier `{}` names no app under tests/corpus or tests/corpus_test_run \
             — a stale entry holds the ratchet open on debt that no longer exists",
            c.app
        );
    }
}
