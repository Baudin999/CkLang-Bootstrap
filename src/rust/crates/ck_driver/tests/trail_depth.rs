//! **The call-depth fold** — `plan_call_stack.md` §2.2 Stage 2, ruling #46 (2).
//!
//! The crash trail is a `Ring` whose capacity is the program's maximum call
//! DEPTH in frames, and ruling #46 (2) attaches a binding condition to it:
//!
//! > Stage 2 commits NO capacity until the `call_indirect` edge is probed —
//! > the graph either prices indirect edges from [the declared targets] or
//! > indirect calls are refused on raising paths. **A capacity over a graph
//! > with invisible edges is a magic number wearing a derivation.**
//!
//! This gate holds the two facts that condition rests on, both read off the
//! real corpus through `ck_driver::compile::app_trail_capacity` (front-end
//! only — no containers, no run, the `unbounded_inventory.rs` shape):
//!
//! 1. **Zero unpriced indirect sites**, across both corpus roots. The one
//!    `FuncAddr` producer is `compile::testfloor`'s synthetic entry, whose
//!    target set IS statically enumerable, and no app body holds an indirect
//!    site at all. When LC8's closure conversion lands one that no producer
//!    enumerated, this fails — which is the point: the capacity fails CLOSED
//!    (`UnboundedReason::IndirectTargetUnknown`) rather than shortening a chain
//!    in silence.
//! 2. **What the roots reach today**, pinned as evidence for the sub-slice that
//!    sizes the Ring: a `fn main` unit's depth is its own chain, and an ACTOR
//!    unit has no roots at all — its handlers are unreachable here. See
//!    `sizes::fns::trail_capacity` for why (an app-only graph, and an actor
//!    page that declares no entry), and Stage 4 for the `EntryKind` work that
//!    closes it.

use std::path::{Path, PathBuf};

use ck_driver::compile::app_trail_capacity;

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn stdlib_root() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// Every directory under every corpus root, as `("<root>/<app>", path)`.
/// Directory iteration IS the membership rule — there is no app list.
fn corpus_apps(root: &Path) -> Vec<(String, PathBuf)> {
    let mut apps = Vec::new();
    for corpus in ck_cktest::CORPUS_ROOTS {
        let dir = root.join("tests").join(corpus);
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .filter_map(Result::ok);
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                apps.push((format!("{corpus}/{name}"), path));
            }
        }
    }
    apps.sort();
    apps
}

#[test]
fn no_corpus_app_holds_an_indirect_call_site_the_producer_did_not_enumerate() {
    let root = repo_root();
    let stdlib = stdlib_root();
    let mut answered = 0;
    let mut offenders: Vec<String> = Vec::new();
    for (app, dir) in corpus_apps(&root) {
        // An app whose closure does not resolve contributes nothing: it has no
        // graph to price. Its diagnostics are frozen by `corpus.rs`.
        let Ok(trail) = app_trail_capacity(&dir, &stdlib) else {
            continue;
        };
        answered += 1;
        if trail.unpriced_indirect > 0 {
            offenders.push(format!("{app}: {} fn(s)", trail.unpriced_indirect));
        }
    }
    assert!(
        answered > 50,
        "the sweep answered for only {answered} apps — it stopped looking"
    );
    assert!(
        offenders.is_empty(),
        "ruling #46 (2): a capacity over a graph with invisible edges is a magic \
         number wearing a derivation. Unpriced indirect sites:\n  {}",
        offenders.join("\n  ")
    );
}

#[test]
fn a_fn_main_unit_counts_its_deepest_chain_in_frames() {
    // `algorithms_DFS` is the shape that makes the unit visible: `fn main`
    // calls `fn rec<13> visit`, a self-recursive SCC that stacks
    // `|SCC| × (N + 1)` = 14 activations, and `visit` calls further helpers.
    // So the depth is main(1) + visit(14) + the deepest helper tail — a number
    // in the teens, which no byte total ever is.
    let stdlib = stdlib_root();
    let dir = ck_cktest::corpus_app_dir(&repo_root(), "algorithms_DFS");
    let trail = app_trail_capacity(&dir, &stdlib).expect("algorithms_DFS resolves");
    assert_eq!(trail.roots, vec!["fn main".to_owned()], "the one entry");
    assert_eq!(trail.unpriced_indirect, 0);
    assert!(trail.depth.is_bounded(), "{:?}", trail.depth);
    assert!(
        (15..=40).contains(&trail.depth.bounded_bytes),
        "a frame COUNT (main + the rec<13> SCC's 14 + a tail), not a byte \
         total: {} frames over {} reachable fns",
        trail.depth.bounded_bytes,
        trail.reachable.len()
    );
}

#[test]
fn an_actor_units_receive_handlers_are_not_reachable_from_the_entry_roots() {
    // THE FACT THE NEXT SUB-SLICE NEEDS, pinned rather than assumed.
    //
    // `counter_inc` is a two-module actor app: `Main` starts a `Counter` and
    // sends it six messages; `Counter` declares two `receive` handlers. It
    // declares NO `fn main` and NO `test fn`, so the size query's root set is
    // empty and the trail capacity is 0 frames — while the handlers and the
    // whole §2a lifecycle sit right there in the plan, unreached.
    let stdlib = stdlib_root();
    let dir = ck_cktest::corpus_app_dir(&repo_root(), "counter_inc");
    let trail = app_trail_capacity(&dir, &stdlib).expect("counter_inc resolves");
    assert_eq!(trail.unpriced_indirect, 0);
    assert!(
        trail.roots.is_empty(),
        "an actor page declares no entry, so there is nothing to root the trail \
         at (ruling #40 / DET-2 — Stage 4 gives `spawn` and each `receive` a \
         root): {:?}",
        trail.roots
    );
    assert!(
        trail.reachable.is_empty(),
        "no roots, nothing reached: {:?}",
        trail.reachable
    );
    assert_eq!(
        trail.depth.bounded_bytes, 0,
        "0 frames is the honest answer for a unit with no entry — and it is \
         NOT a Ring capacity; the trail for an actor must be folded over the \
         handler roots Stage 4 enumerates"
    );
}
