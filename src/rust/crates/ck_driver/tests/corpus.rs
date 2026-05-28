//! End-to-end runs of the real CkLang corpus apps under `tests/corpus/`.
//!
//! Each app under that tree is a permanent contract: it must always load and
//! run cleanly through whichever order of the runtime cascade is currently
//! built. The assertions ratchet *up* as the runtime grows — today, with the
//! order-1 substrate and trivial behavior, a corpus app's `actor Main` is
//! observable as `ActorSpawned` → `ActorDespawned { Normal }`; later, when
//! the evaluator (order 2) and effects land, this test gets to assert on the
//! body's effect-call meta events too.

use std::path::PathBuf;

use ck_driver::app::run_actor;
use ck_rt::{ActorId, DespawnReason, MetaEvent};

/// Where the repo's `tests/corpus/` lives, relative to this integration test's
/// own crate. `CARGO_MANIFEST_DIR` is `<repo>/src/rust/crates/ck_driver`; the
/// repo root is four parents up.
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    let _ = ancestors.next(); // crates/ck_driver
    let _ = ancestors.next(); // crates
    let _ = ancestors.next(); // rust
    let _ = ancestors.next(); // src
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn corpus_main(app: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(app).join("Main.ck")
}

/// Run `tests/corpus/<app>/Main.ck`'s `actor Main` through the order-1
/// substrate and return the recorded meta stream. Panics on any load / lookup
/// failure — the corpus contract is that these apps always pass.
fn run_corpus_main(app: &str) -> Vec<MetaEvent> {
    let path = corpus_main(app);
    run_actor(&path, "Main")
        .unwrap_or_else(|err| panic!("corpus app `{app}` failed to run:\n{err}"))
}

/// The order-1 lifecycle shape every corpus actor emits today: root supervisor
/// boot → child spawn → child clean despawn. Later orders insert more events
/// between spawn and despawn (assert observations, message traffic) without
/// changing the boundary events.
fn assert_clean_lifecycle(events: &[MetaEvent], actor_name: &str) {
    let [boot, spawn, despawn] = events else {
        panic!(
            "expected 3 lifecycle events for `{actor_name}`, got {}: {events:#?}",
            events.len()
        );
    };

    match boot {
        MetaEvent::ActorSpawned {
            actor,
            kind,
            parent,
        } => {
            assert_eq!(*actor, ActorId(0), "root supervisor is #0");
            assert_eq!(kind, "RootSupervisor");
            assert_eq!(*parent, None, "root supervisor has no parent");
        }
        other => panic!("first event should be the root supervisor spawn: {other:?}"),
    }

    let spawned_id = match spawn {
        MetaEvent::ActorSpawned {
            actor,
            kind,
            parent,
        } => {
            assert_eq!(kind, actor_name, "second event spawns `{actor_name}`");
            assert_eq!(
                *parent,
                Some(ActorId(0)),
                "`{actor_name}` is parented to the root supervisor",
            );
            assert_ne!(*actor, ActorId(0), "`{actor_name}` gets a fresh id");
            *actor
        }
        other => panic!("second event should be `{actor_name}` spawn: {other:?}"),
    };

    match despawn {
        MetaEvent::ActorDespawned { actor, reason } => {
            assert_eq!(*actor, spawned_id, "the same actor that spawned must despawn");
            assert_eq!(
                *reason,
                DespawnReason::Normal,
                "order-1 trivial behavior runs to completion",
            );
        }
        other => panic!("third event should be `{actor_name}` despawn: {other:?}"),
    }
}

#[test]
fn noop_corpus_app_loads_and_runs_main_through_a_clean_lifecycle() {
    let events = run_corpus_main("noop");
    assert_clean_lifecycle(&events, "Main");
}

#[test]
fn hello_world_corpus_app_loads_and_runs_main_through_a_clean_lifecycle() {
    // `helloWorld` exercises a non-trivial body (`let greeting = "..."`) that
    // the order-1 substrate doesn't yet evaluate — the lifecycle is identical
    // to `noop` until order 2 lands, then this test ratchets up to assert on
    // the body's effect calls / asserts.
    let events = run_corpus_main("helloWorld");
    assert_clean_lifecycle(&events, "Main");
}

#[test]
fn invalid_actor_body_corpus_app_must_fail_to_load() {
    // Negative companion to `noop` / `helloWorld`: the spawn body references an
    // undeclared name, so body resolution (N3) must fire **E0301** and the
    // loader must refuse to start. If this test ever passes the "Ok" branch,
    // the post-`collect_module` gate has regressed and "garbage body silently
    // spawns" is back.
    let path = corpus_main("invalid-actor-body");
    let err = run_actor(&path, "Main").expect_err(
        "invalid-actor-body must not load — its spawn body is intentionally broken",
    );
    assert!(
        err.contains("E0301"),
        "expected E0301 on the undeclared name in invalid-actor-body, got:\n{err}"
    );
    assert!(
        err.contains("nonexistent_helper"),
        "diagnostic should name the undeclared symbol `nonexistent_helper`, got:\n{err}"
    );
}

/// Every corpus app must be reachable from the repo and conform to the
/// `tests/corpus/<app>/Main.ck` shape every corpus test relies on. New apps
/// added to this list need a matching `#[test]` above (positive or negative)
/// so they actually exercise the pipeline.
#[test]
fn every_listed_corpus_app_has_a_main_file() {
    for app in ["noop", "helloWorld", "invalid-actor-body"] {
        let main = corpus_main(app);
        assert!(
            main.is_file(),
            "corpus app `{app}` is missing its entry file at {}",
            main.display(),
        );
        // Sanity: the file is readable. If a future commit moves or renames
        // it, this fires before the actor tests, giving a sharper error.
        assert!(
            std::fs::read_to_string(&main).is_ok(),
            "corpus app `{app}` entry file is unreadable: {}",
            main.display(),
        );
    }
}
