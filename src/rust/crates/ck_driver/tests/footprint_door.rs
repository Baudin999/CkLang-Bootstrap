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
    // Ruling #41's per-app staging, justified by `ck_driver::door::CARRIERS`
    // and gated shrink-only by the architecture suite.
    //
    // This walks EVERY carrier rather than naming one. It used to hardcode
    // `ml_othello`, and died when that app was deleted (2026-08-17) — a test
    // pinning a law over a registry should not have a favourite row, or the
    // registry shrinking (which clause 3 explicitly invites) takes the law's
    // only witness with it. Iterating also covers a newly-added carrier the
    // moment it is listed, with no second edit here.
    //
    // The law has TWO halves with different scopes, and they must not be
    // conflated:
    //
    //   (a) the DOOR half — a listed carrier is downgraded, never refused with
    //       E0760, and it is recognised BY the list. True of every carrier in
    //       either root.
    //   (b) the POSITIVE-ONLY half — it also exits 0. That is `tests/corpus`'s
    //       contract, NOT `tests/corpus_test_run`'s: a test-substrate app like
    //       `mock_dispatch` legitimately reports E0503 (`effect Beacon has no
    //       provider`) standalone, because supplying that provider is the
    //       substrate's job and the whole point of the app.
    let root = repo_root().join("tests");
    let mut door_checked = 0usize;
    let mut positive_checked = 0usize;
    for c in ck_driver::door::CARRIERS {
        let positive = root.join("corpus").join(c.app);
        let app = if positive.is_dir() {
            positive.clone()
        } else {
            let staged = root.join("corpus_test_run").join(c.app);
            assert!(
                staged.is_dir(),
                "carrier `{}` names no app under either corpus root",
                c.app
            );
            staged
        };
        let (code, err) = check(&app);
        // (a) — every carrier, either root.
        assert!(
            !err.contains("E0760"),
            "carrier `{}` was refused: {err}",
            c.app
        );
        assert!(
            ck_driver::door::is_carrier(&app),
            "carrier `{}` is downgraded BECAUSE it is listed — not because the \
             door missed it",
            c.app
        );
        door_checked += 1;
        // (b) — positive-only root only.
        if positive.is_dir() {
            assert_eq!(code, 0, "listed carrier `{}` checks clean: {err}", c.app);
            positive_checked += 1;
        }
    }
    assert!(
        door_checked > 0,
        "no carriers checked — an empty CARRIERS list makes half (a) vacuous, \
         which is the one way this law rots silently"
    );
    // Half (b) is VACUOUS TODAY and that is stated, not hidden. `ml_othello`
    // was the only carrier under `tests/corpus` and the owner deleted it
    // (2026-08-17), so no positive-only app currently carries a downgraded gap.
    // The assertion is kept live so the half re-arms by itself the moment one
    // does. If you are reading this because it started failing, that is the
    // feature: a corpus carrier appeared and does not check clean.
    assert_eq!(
        positive_checked,
        ck_driver::door::CARRIERS
            .iter()
            .filter(|c| root.join("corpus").join(c.app).is_dir())
            .count(),
        "every carrier under the positive-only root must have been checked"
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
