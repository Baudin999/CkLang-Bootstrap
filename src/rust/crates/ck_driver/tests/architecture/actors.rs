//! R9 / R10 — the **actor topology and drive** rules (owner rulings 2026-07-24
//! and D4), error-level like every rule in this harness: the Supervisor is an
//! ORDINARY actor started by Bootstrap, the killed inverted topology — the
//! first child birthing its own parent — stays dead, and no page-local text
//! scan for spawn targets ever comes back. Split to a sibling module to hold
//! `main.rs` under its own R3 cap.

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

/// Every crate's `src/` file, the R6/R9 scan scope.
fn crate_sources() -> (PathBuf, Vec<PathBuf>) {
    let root = workspace_root();
    let mut files = Vec::new();
    for (crate_name, _) in EXPECTED_GRAPH {
        collect_rs_files(
            &root.join("crates").join(crate_name).join("src"),
            &mut files,
        );
    }
    (root, files)
}

/// R10 (the drive, owner decision D4): **an actor is driven by its own tick,
/// never by somebody else reading its page.**
///
/// The deleted shape was the receive-less root's registry pump: `build_pump`
/// walked one `spawn` function's CST for `let h = Actor::start::<Mod::Ty>()`
/// binders and appended
/// `while<1024> Supervisor::live(c.sup) { Mod::ck_drain(c.sup, h.id); }` to
/// that body. It was **page-local by construction** — it could only see the
/// starts written in the text in front of it — so an actor started inside a
/// `receive`, or inside a helper, or one level further down, was registered,
/// addressable and never dispatched. A root → child → grandchild app printed
/// the child's line, never the grandchild's, and then tripped the pump's own
/// `while<1024>` bound.
///
/// Every actor now registers ONE `Floor::tick` in its own generated `ck_start`
/// and drains its OWN mailboxes, so a grandchild is identical to a child. This
/// rule keeps the scan from growing back, in three shapes:
///
/// - the three deleted fn names, as identifiers anywhere in a crate source;
/// - the pump's generated loop head (`Supervisor::live(`) — the registry's
///   emptying is the Supervisor's own state read, never a probe a spawner
///   emits into somebody else's page;
/// - a drain call routed through a SPAWNER's receiver (`ck_drain(c.sup`),
///   which is the pump's call shape and nothing else's: an actor's own drive
///   drains through the cell and id its tick row carried.
///
/// The positive half matters as much: a rule satisfied by there being no drive
/// at all would be a rule that passed on a broken tree, so the drive's
/// registration must be present.
///
/// Red-proof: restoring `fn build_pump`, or emitting either banned string from
/// any crate source, fails this test; deleting the `Floor::tick(ck_beat`
/// registration fails it too.
#[test]
fn r10_no_page_local_scan_for_spawn_targets() {
    let (root, files) = crate_sources();
    let mut violations = Vec::new();
    let mut registers_the_drive = false;
    for path in &files {
        let text =
            fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        let rel = path.strip_prefix(&root).unwrap_or(path);
        for (banned, why) in [
            ("build_pump", "the deleted receive-less root pump"),
            (
                "collect_spawn_targets",
                "the deleted page-local scan for child starts",
            ),
            (
                "spawn_target_of_let",
                "the deleted per-`let` spawn-target reader",
            ),
            (
                "Supervisor::live(",
                "the pump's loop head — the registry's emptying is the Supervisor's own \
                 state read, never a probe emitted into a spawner's page",
            ),
            (
                "ck_drain(c.sup",
                "a drain routed through a SPAWNER's receiver — an actor drains itself, \
                 off the cell and id its own tick row carries",
            ),
        ] {
            if text.contains(banned) {
                violations.push(format!("  - {}: banned `{banned}` ({why})", rel.display()));
            }
        }
        registers_the_drive |= text.contains("Floor::tick(ck_beat");
    }
    assert!(
        registers_the_drive,
        "architectural-rule R10 violated: no crate source registers the per-actor drive \
         (`Floor::tick(ck_beat, …)`). The rule must not be satisfiable by there being no \
         drive at all"
    );
    assert!(
        violations.is_empty(),
        "architectural-rule R10 violated (a page-local scan for spawn targets came back):\n{}",
        violations.join("\n")
    );
}
