//! `RUNTIME_EXEMPT` — the runtime-gate exemption allow-list — plus the
//! disk-app helpers and the `runtime_coverage_is_exhaustive` gate `#[test]`
//! that reconciles it and [`crate::registry::RUNTIME_TESTED`] against the
//! corpus on disk. Split out of the former single-file `runtime_registry.rs`
//! (R3); see the crate doc (`main.rs`) for the two-tier contract.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::registry::RUNTIME_TESTED;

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

/// The corpus app directory `<repo>/tests/corpus/<name>`.
fn corpus_dir(app: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(app)
}

/// The app's `Main.ck` entry file.
fn corpus_main(app: &str) -> PathBuf {
    corpus_dir(app).join("Main.ck")
}

/// Every corpus app on disk, sorted — the data-driven ground truth.
fn corpus_apps() -> Vec<String> {
    let root = repo_root().join("tests").join("corpus");
    let mut apps: Vec<String> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("read tests/corpus: {e}"))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    apps.sort();
    apps
}

/// The runtime-gate **exemption** allow-list: (app name, one-line
/// justification). An app listed here is excused from the "clean + runnable
/// ⇒ must appear in [`RUNTIME_TESTED`]" requirement in
/// `runtime_coverage_is_exhaustive` — owner ruling (2026-07-19): the tensor
/// research stones are runtime-gate exceptions and do not need a `#[test]`.
///
/// This is a CLAUDE.md-rule-4 allow-list: every row's justification is the
/// reason THIS app is exempt, never a shared blanket excuse, and adding a row
/// is a conscious per-app decision — never a prefix/glob wildcard over
/// `tensor_*`. `runtime_coverage_is_exhaustive` stale-checks this list the
/// same way it stale-checks `RUNTIME_TESTED`: every entry must exist on disk,
/// and an app cannot be in both lists (an exempt app with a runtime test is a
/// stale exemption — remove the row).
pub(crate) const RUNTIME_EXEMPT: &[(&str, &str)] = &[
    (
        "tensor_attention",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_backprop",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_bisect",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_compose",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_fed",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_fedv2",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_isolate",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_matvec",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_race",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_train",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_ttt",
        "owner ruling 2026-07-19 (extended 2026-07-20 to the ml-challenges stones): tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_ttt_fed",
        "owner ruling 2026-07-19 (extended 2026-07-20 to the ml-challenges stones): tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_ttt_unlearn",
        "owner ruling 2026-07-19 (extended 2026-07-20 to the ml-challenges stones): tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_unlearn",
        "owner ruling 2026-07-19: tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
    (
        "tensor_xor",
        "owner ruling 2026-07-19 (extended 2026-07-20 to the ml-challenges stones): tensor research stones are runtime-gate exceptions — no #[test] required",
    ),
];

/// Disk-derived runtime-coverage gate. The corpus app set comes from
/// [`corpus_apps`] (the directory listing), never a hand-kept list, so a new app
/// is under the gate the moment it lands. The contract, for every app on disk:
///
/// - **runnable** = it has a `Main.ck` entry; **clean** = it ships no `trap.md`.
/// - A clean, runnable app MUST appear in [`RUNTIME_TESTED`] — emptying a
///   `trap.md` cannot silently leave a runnable app un-run (the silent cap this
///   replaces: the retired hand-typed 3-app list over 11 apps on disk) —
///   UNLESS it is listed in [`RUNTIME_EXEMPT`] (owner ruling, 2026-07-19: the
///   tensor research stones are runtime-gate exceptions, no `#[test]` required).
/// - Every [`RUNTIME_TESTED`] entry must exist on disk, be clean (a runtime test
///   asserts against a finished front-end, so the app may not still declare a
///   `trap.md`), and have a readable `Main.ck`.
/// - Every [`RUNTIME_EXEMPT`] entry must exist on disk, and an app may not be
///   in both [`RUNTIME_EXEMPT`] and [`RUNTIME_TESTED`] at once (an exempt app
///   with a runtime test is a stale exemption row).
///
/// Apps without a `Main.ck` are library units (e.g. `stdlib`, `types`); they are
/// diagnostics-only by construction and carry no runtime obligation here.
#[test]
fn runtime_coverage_is_exhaustive() {
    let apps = corpus_apps();
    let tested: BTreeSet<&str> = RUNTIME_TESTED.iter().copied().collect();
    let exempt: BTreeSet<&str> = RUNTIME_EXEMPT.iter().map(|(app, _)| *app).collect();
    let mut failures = Vec::new();

    // No stale entries: every RUNTIME_TESTED app exists on disk.
    for app in &tested {
        if !apps.iter().any(|a| a == app) {
            failures.push(format!(
                "`RUNTIME_TESTED` lists `{app}`, which is not a corpus app on disk",
            ));
        }
    }

    // No stale entries: every RUNTIME_EXEMPT app exists on disk.
    for app in &exempt {
        if !apps.iter().any(|a| a == app) {
            failures.push(format!(
                "`RUNTIME_EXEMPT` lists `{app}`, which is not a corpus app on disk",
            ));
        }
    }

    // An app cannot be both tested and exempt: a runtime test makes the
    // exemption row stale.
    for app in tested.intersection(&exempt) {
        failures.push(format!(
            "corpus app `{app}` is in both `RUNTIME_TESTED` and `RUNTIME_EXEMPT`; it has a \
             runtime test — remove the exemption row",
        ));
    }

    for app in &apps {
        let runnable = corpus_main(app).is_file();
        let clean = !corpus_dir(app).join("trap.md").is_file();
        let is_tested = tested.contains(app.as_str());
        let is_exempt = exempt.contains(app.as_str());

        // A clean, runnable app with no runtime test is the silent cap we forbid
        // — unless it is a declared RUNTIME_EXEMPT exception.
        if clean && runnable && !is_tested && !is_exempt {
            failures.push(format!(
                "corpus app `{app}` compiles clean (no trap.md) and is runnable (has Main.ck) \
                 but has no runtime `#[test]`; write one and add `{app}` to `RUNTIME_TESTED` \
                 (do not leave a clean app diagnostics-only)",
            ));
        }

        if is_tested {
            if !clean {
                failures.push(format!(
                    "corpus app `{app}` is in `RUNTIME_TESTED` but still ships a `trap.md`; a \
                     runtime test must assert against a clean front-end — remove it from \
                     `RUNTIME_TESTED` until the trap.md empties",
                ));
            }
            let main = corpus_main(app);
            if let Err(e) = std::fs::read_to_string(&main) {
                failures.push(format!(
                    "runtime-tested corpus app `{app}` has no readable entry at {}: {e}",
                    main.display(),
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "runtime-coverage gate failed ({} issue(s)):\n\n{}",
        failures.len(),
        failures.join("\n\n"),
    );
}
