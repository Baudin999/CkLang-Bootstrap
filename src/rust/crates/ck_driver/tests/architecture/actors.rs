//! R9 — the **supervisor topology** rule (owner ruling 2026-07-24), error-level
//! like every rule in this harness: the Supervisor is an ORDINARY actor started
//! by Bootstrap, and the killed inverted topology — the first child birthing
//! its own parent — stays dead. Split to a sibling module to hold `main.rs`
//! under its own R3 cap.

use std::fs;
use std::path::PathBuf;

use super::{EXPECTED_GRAPH, collect_rs_files, workspace_root};

/// The stdlib pages the rule scans, relative to the repo root.
fn stdlib_dir() -> PathBuf {
    workspace_root()
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repo root above src/rust")
        .join("tests")
        .join("corpus")
        .join("stdlib")
}

/// R9: the inverted supervisor topology the 2026-07-24 owner ruling killed is
/// banned from ever reappearing (the R6 banned-symbol discipline). The deleted
/// shapes:
///
/// - `Supervisor.ck` bespoke non-actor lifecycle surface — `fn begin`,
///   `fn finish`, a free `fn start` (the `mmap`-returning registry
///   acquisition). The page must instead declare `actor Supervisor` (the
///   registry is its own actor-scope state).
/// - `Bootstrap.ck` calling that surface (`Supervisor::begin` / `finish` /
///   `start`).
/// - The lifecycle emitter generating `Supervisor::start()` inside an
///   `impl Actor<T>` body (the child-births-its-parent root special case) —
///   scanned across every crate's `src/`, the R6 rule's scope, so a re-homed
///   emission fails identically.
///
/// Red-proof: adding `fn begin() -> Unit` back to Supervisor.ck, or the
/// banned qualified call to any crate source, fails this test.
#[test]
fn r9_killed_supervisor_topology_stays_dead() {
    let stdlib = stdlib_dir();
    let mut violations = Vec::new();
    let sup = fs::read_to_string(stdlib.join("Supervisor.ck")).expect("read Supervisor.ck");
    for banned in ["fn begin", "fn finish", "fn start"] {
        if sup.contains(banned) {
            violations.push(format!(
                "  - stdlib Supervisor.ck: banned bespoke lifecycle surface `{banned}`"
            ));
        }
    }
    if !sup.contains("actor Supervisor") {
        violations.push(
            "  - stdlib Supervisor.ck: the Supervisor must be declared `actor Supervisor` \
             (owner 2026-07-24)"
                .to_owned(),
        );
    }
    let boot = fs::read_to_string(stdlib.join("Bootstrap.ck")).expect("read Bootstrap.ck");
    for tail in ["begin", "finish", "start"] {
        let banned = format!("Supervisor::{tail}");
        if boot.contains(&banned) {
            violations.push(format!(
                "  - stdlib Bootstrap.ck: banned inverted-topology call `{banned}`"
            ));
        }
    }
    // The generated-text half: no crate source may emit (or name) the
    // child-births-its-parent call. The banned string is assembled so this
    // rule's own text stays out of its scan scope by construction.
    let banned_call = format!("Supervisor::{}", "start");
    let root = workspace_root();
    let mut src_files = Vec::new();
    for (crate_name, _) in EXPECTED_GRAPH {
        collect_rs_files(
            &root.join("crates").join(crate_name).join("src"),
            &mut src_files,
        );
    }
    for path in &src_files {
        let text =
            fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        if text.contains(&banned_call) {
            let rel = path.strip_prefix(&root).unwrap_or(path);
            violations.push(format!(
                "  - {}: banned root special case `{banned_call}` (the generated \
                 child-births-its-parent call)",
                rel.display()
            ));
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R9 violated (the killed inverted supervisor topology reappeared):\n{}",
        violations.join("\n")
    );
}
