//! [`RUNTIME_EXEMPT`] — the one surviving allow-list — and the
//! `runtime_coverage_is_exhaustive` gate that reconciles it against the two
//! corpus trees on disk. See the crate doc (`main.rs`) for the contract.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// Apps that live in the READ tree (`tests/corpus/`) despite being clean and
/// runnable — a deliberate choice not to execute them, one justified row each
/// (CLAUDE.md rule 4). A new exemption is a conscious addition, never a prefix
/// wildcard.
const RUNTIME_EXEMPT: &[(&str, &str)] = &[
    // Owner ruling 2026-07-19: the tensor research stones are runtime-gate
    // exceptions — they are experiments being read, not contracts being held.
    (
        "tensor_attention",
        "owner 2026-07-19: tensor research stone",
    ),
    ("tensor_backprop", "owner 2026-07-19: tensor research stone"),
    ("tensor_bisect", "owner 2026-07-19: tensor research stone"),
    ("tensor_compose", "owner 2026-07-19: tensor research stone"),
    ("tensor_fed", "owner 2026-07-19: tensor research stone"),
    ("tensor_fedv2", "owner 2026-07-19: tensor research stone"),
    ("tensor_isolate", "owner 2026-07-19: tensor research stone"),
    ("tensor_matvec", "owner 2026-07-19: tensor research stone"),
    ("tensor_race", "owner 2026-07-19: tensor research stone"),
    ("tensor_train", "owner 2026-07-19: tensor research stone"),
    ("tensor_ttt", "owner 2026-07-19: tensor research stone"),
    ("tensor_ttt_fed", "owner 2026-07-19: tensor research stone"),
    (
        "tensor_ttt_unlearn",
        "owner 2026-07-19: tensor research stone",
    ),
    ("tensor_unlearn", "owner 2026-07-19: tensor research stone"),
    ("tensor_xor", "owner 2026-07-19: tensor research stone"),
    // Owner ruling 2026-08-11: the drag-race benchmarks each sieve for a FIXED
    // 5-second window and report a pass count. Their output is a score, not an
    // assertion — gating on it would be gating on this machine's wall clock —
    // and eight of them would add ~40s to every suite run for no contract.
    // `primes_actor` (the same sieve, proof-chain form) IS run.
    (
        "primes_actor_garage",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    (
        "primes_actor_garage_bitwise",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    (
        "primes_actor_garage_bitwise_v2",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    (
        "primes_actor_garage_bitwise_v3",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    (
        "primes_actor_garage_bitwise_v4",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    (
        "primes_actor_garage_wheel_v1",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    (
        "primes_actor_garage_wheel_v2",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    (
        "primes_actor_garage_wheel_v3",
        "owner 2026-08-11: 5s benchmark, score not contract",
    ),
    // Interactive: the game READS stdin, so its contract cannot be expressed as
    // a declarative `run.md` (the sweep gives it no input and it prints "Bye."
    // at EOF). It keeps its bespoke `ml_tictactoe_run.rs`, which drives the
    // moves — so this row means "not in the sweep", NOT "not covered".
    (
        "ml_tictactoe",
        "interactive stdin; covered by ml_tictactoe_run.rs",
    ),
];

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

/// Directory names under `tests/<tree>/`, sorted — the disk-derived ground truth.
fn apps_in(tree: &str) -> Vec<String> {
    let root = repo_root().join("tests").join(tree);
    let mut apps: Vec<String> = std::fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("read tests/{tree}: {e}"))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    apps.sort();
    apps
}

#[test]
fn runtime_coverage_is_exhaustive() {
    let read_tree = apps_in("corpus");
    let run_tree: BTreeSet<String> = apps_in("corpus_test_run").into_iter().collect();
    let exempt: BTreeSet<&str> = RUNTIME_EXEMPT.iter().map(|(app, _)| *app).collect();

    let mut failures = Vec::new();

    // (1) No stale exemptions.
    for app in &exempt {
        if !read_tree.iter().any(|a| a == app) {
            failures.push(format!(
                "`RUNTIME_EXEMPT` lists `{app}`, which is not a directory in tests/corpus/",
            ));
        }
    }

    // (2) Exempt AND run is contradictory.
    for app in &exempt {
        if run_tree.contains(*app) {
            failures.push(format!(
                "`{app}` is in `RUNTIME_EXEMPT` but also lives in tests/corpus_test_run/, \
                 where it IS run — drop the exemption row",
            ));
        }
    }

    // (3) The hole the split introduces: a clean, runnable app parked in the
    // read tree where nothing executes it.
    for app in &read_tree {
        let dir = repo_root().join("tests").join("corpus").join(app);
        let runnable = dir.join("Main.ck").is_file();
        let clean = !dir.join("trap.md").is_file();
        if clean && runnable && !exempt.contains(app.as_str()) {
            failures.push(format!(
                "corpus app `{app}` compiles clean (no trap.md) and is runnable (has Main.ck) \
                 but sits in tests/corpus/, where nothing runs it.\n  \
                 Move it to tests/corpus_test_run/ and give it a `run.md`, or add a justified \
                 `RUNTIME_EXEMPT` row saying why it must not be run.",
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "runtime-coverage gate failed ({} issue(s)):\n\n{}",
        failures.len(),
        failures.join("\n\n"),
    );
}
