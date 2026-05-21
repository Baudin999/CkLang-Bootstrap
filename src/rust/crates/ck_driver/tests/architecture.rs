//! Architectural-rule tests, enforced as a unit test per the project quality
//! gates ([../../../../docs/principles.md#quality-rules-non-negotiable]).
//!
//! These tests describe the *intended* crate-dependency graph as a constant
//! and validate the workspace's actual `Cargo.toml` files against it. Any
//! drift — a new dependency, a removed crate, a back-edge — fails a test
//! that the user (or AI) must consciously resolve: update the constant, fix
//! the manifest, or justify the change. The constant **is** the contract;
//! the test is the enforcement.
//!
//! Slice 1 enforces two rules:
//!   R1: every inter-crate dependency declared in any workspace Cargo.toml
//!       must appear in `EXPECTED_GRAPH` for the depending crate.
//!   R2: the directed graph induced by `EXPECTED_GRAPH` is acyclic.
//!
//! When this set of rules expands (max-cycle-length, max-function-length,
//! max-file-length), add one #[test] per rule so failures stay individually
//! addressable.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// The intended dependency graph. Each entry is
/// `(crate_name, &[direct_workspace_deps])`. Keep alphabetised by crate name
/// — alphabetical order makes drift PR-reviewable at a glance.
///
/// Adding a crate or an edge means editing this table and the corresponding
/// `Cargo.toml` in the same change.
const EXPECTED_GRAPH: &[(&str, &[&str])] = &[
    (
        "ck_cktest",
        &["ck_diag", "ck_lex", "ck_parser", "ck_span", "ck_syntax"],
    ),
    ("ck_db", &[]),
    ("ck_diag", &["ck_span"]),
    ("ck_driver", &["ck_cktest", "ck_diag", "ck_lex", "ck_span"]),
    ("ck_effects", &["ck_diag", "ck_hir", "ck_span"]),
    ("ck_eval", &["ck_diag", "ck_hir", "ck_span"]),
    ("ck_hir", &["ck_span"]),
    ("ck_lex", &["ck_diag", "ck_span"]),
    ("ck_parser", &["ck_diag", "ck_lex", "ck_span", "ck_syntax"]),
    ("ck_resolve", &["ck_diag", "ck_hir", "ck_span", "ck_syntax"]),
    ("ck_span", &[]),
    ("ck_syntax", &["ck_lex", "ck_span"]),
    ("ck_types", &["ck_diag", "ck_hir", "ck_span"]),
    ("ckc", &["ck_driver"]),
];

#[test]
fn r1_manifests_match_expected_graph() {
    let workspace_root = workspace_root();
    let mut errors = Vec::new();

    for (crate_name, expected_deps) in EXPECTED_GRAPH {
        let manifest = workspace_root
            .join("crates")
            .join(crate_name)
            .join("Cargo.toml");
        let actual = read_workspace_deps(&manifest)
            .unwrap_or_else(|e| panic!("failed to read {manifest:?}: {e}"));
        let expected: BTreeSet<&str> = expected_deps.iter().copied().collect();
        let actual: BTreeSet<String> = actual.into_iter().collect();
        let expected_owned: BTreeSet<String> = expected.iter().map(|s| (*s).to_string()).collect();

        let extra: Vec<_> = actual.difference(&expected_owned).collect();
        let missing: Vec<_> = expected_owned.difference(&actual).collect();

        if !extra.is_empty() {
            errors.push(format!(
                "crate `{crate_name}` declares workspace deps not in EXPECTED_GRAPH: {extra:?}"
            ));
        }
        if !missing.is_empty() {
            errors.push(format!(
                "crate `{crate_name}` is missing expected workspace deps: {missing:?}"
            ));
        }
    }

    assert!(
        errors.is_empty(),
        "architectural-rule R1 violated:\n  - {}",
        errors.join("\n  - ")
    );
}

#[test]
fn r2_expected_graph_is_acyclic() {
    // Kahn's algorithm: a graph has a cycle iff topo-sort cannot consume all nodes.
    let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
    let mut reverse: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

    for (krate, _) in EXPECTED_GRAPH {
        indegree.entry(krate).or_insert(0);
        reverse.entry(krate).or_default();
    }
    for (krate, deps) in EXPECTED_GRAPH {
        for dep in *deps {
            *indegree.entry(krate).or_insert(0) += 1;
            reverse.entry(dep).or_default().push(krate);
        }
    }

    let mut queue: VecDeque<&str> = indegree
        .iter()
        .filter_map(|(k, &d)| (d == 0).then_some(*k))
        .collect();
    let mut consumed = 0usize;

    while let Some(k) = queue.pop_front() {
        consumed += 1;
        if let Some(parents) = reverse.get(k) {
            for parent in parents {
                let entry = indegree.get_mut(parent).expect("indegree entry");
                *entry -= 1;
                if *entry == 0 {
                    queue.push_back(parent);
                }
            }
        }
    }

    assert_eq!(
        consumed,
        EXPECTED_GRAPH.len(),
        "architectural-rule R2 violated: dependency graph contains a cycle"
    );
}

fn workspace_root() -> PathBuf {
    // CARGO_MANIFEST_DIR for ck_driver is `<repo>/src/rust/crates/ck_driver`.
    // The workspace root (where `Cargo.toml` lives) is two levels up.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

/// Read a Cargo.toml manifest and return the names of workspace-internal
/// crates it depends on. "Workspace-internal" = declared via `path = "..."`.
///
/// Hand-rolled, no toml dependency: the format we write is uniform and
/// small. If the format drifts, this parser stops matching and the test
/// fails — which is the right outcome.
fn read_workspace_deps(manifest: &Path) -> Result<Vec<String>, std::io::Error> {
    let text = fs::read_to_string(manifest)?;
    let mut deps = Vec::new();
    let mut in_deps_section = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(stripped) = line.strip_prefix('[') {
            // New section.
            in_deps_section = stripped.starts_with("dependencies]");
            continue;
        }
        if !in_deps_section {
            continue;
        }
        // Expect lines like: `ck_span = { path = "../ck_span" }`
        let Some((name, rest)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim().trim_matches('"');
        // Workspace-internal deps always use `{ path = ... }`. Skip anything
        // else (registry deps, optional sub-keys, etc.).
        if rest.contains("path =") {
            deps.push(name.to_string());
        }
    }

    Ok(deps)
}
