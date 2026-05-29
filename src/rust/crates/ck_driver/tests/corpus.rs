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

use ck_cktest::{Trap, reconcile_traps};
use ck_driver::app::{run_actor, run_test};
use ck_rt::{ActorId, AssertKind, DespawnReason, MetaEvent};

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
    repo_root()
        .join("tests")
        .join("corpus")
        .join(app)
        .join("Main.ck")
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
            assert_eq!(
                *actor, spawned_id,
                "the same actor that spawned must despawn"
            );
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
    let err = run_actor(&path, "Main")
        .expect_err("invalid-actor-body must not load — its spawn body is intentionally broken");
    assert!(
        err.contains("E0301"),
        "expected E0301 on the undeclared name in invalid-actor-body, got:\n{err}"
    );
    assert!(
        err.contains("nonexistent_helper"),
        "diagnostic should name the undeclared symbol `nonexistent_helper`, got:\n{err}"
    );
}

// -- Order 2 (R1 executor-core): assert observations ----------------------

/// Run a top-level `test fn` from the `assertions` corpus app through the
/// real loader + evaluator and return its meta events. Panics on a load
/// error — load is the corpus contract; the *outcome* of the test is what
/// each per-test assertion below inspects.
fn run_assertions_test(test_name: &str) -> Vec<MetaEvent> {
    let path = corpus_main("assertions");
    run_test(&path, test_name)
        .unwrap_or_else(|err| panic!("assertions test `{test_name}` failed to load:\n{err}"))
}

#[test]
fn passing_assert_check_emits_assertevaluated_pass_and_testpassed() {
    let events = run_assertions_test("arithmetic_holds");
    // The order-2 lifecycle inside the spawned actor: TestStarted, then one
    // passing AssertEvaluated, then TestPassed. The actor's spawn/despawn
    // events wrap the whole sequence.
    let has = |needle: fn(&MetaEvent) -> bool| events.iter().any(needle);
    assert!(
        has(
            |e| matches!(e, MetaEvent::TestStarted { test_name, .. } if test_name == "arithmetic_holds")
        ),
        "expected TestStarted for `arithmetic_holds`, got {events:#?}",
    );
    assert!(
        has(|e| matches!(
            e,
            MetaEvent::AssertEvaluated {
                kind: AssertKind::Soft,
                passed: true,
                ..
            }
        )),
        "expected one passing soft AssertEvaluated, got {events:#?}",
    );
    assert!(
        has(
            |e| matches!(e, MetaEvent::TestPassed { test_name, .. } if test_name == "arithmetic_holds")
        ),
        "expected TestPassed, got {events:#?}",
    );
    assert!(
        !has(|e| matches!(e, MetaEvent::TestFailed { .. })),
        "no TestFailed expected, got {events:#?}",
    );
}

#[test]
fn failing_soft_assert_emits_assertevaluated_fail_and_testfailed() {
    let events = run_assertions_test("comparison_fails");
    let assert_evt = events
        .iter()
        .find_map(|e| match e {
            MetaEvent::AssertEvaluated {
                kind: AssertKind::Soft,
                predicate,
                passed,
                ..
            } => Some((predicate.as_str(), *passed)),
            _ => None,
        })
        .expect("an AssertEvaluated event must fire");
    assert!(
        !assert_evt.1,
        "soft assert should report passed=false, got `{}` passed={}",
        assert_evt.0, assert_evt.1,
    );
    let failed_count = events
        .iter()
        .find_map(|e| match e {
            MetaEvent::TestFailed { failed, .. } => Some(failed.len()),
            _ => None,
        })
        .expect("TestFailed must fire with the failed assert list");
    assert_eq!(
        failed_count, 1,
        "the failed soft assert must appear in TestFailed.failed",
    );
    // No fatal violation — soft asserts are collect-all.
    let has_guard_fail = events.iter().any(|e| {
        matches!(
            e,
            MetaEvent::AssertEvaluated {
                kind: AssertKind::Guard,
                passed: false,
                ..
            },
        )
    });
    assert!(
        !has_guard_fail,
        "no guard violation expected for soft-assert failure"
    );
}

#[test]
fn failing_guard_emits_fatal_assertevaluated_and_aborts_the_body() {
    let events = run_assertions_test("guard_violation_aborts");
    // The first emission inside the body is the guard's failure observation.
    let guard_fail = events.iter().any(|e| {
        matches!(
            e,
            MetaEvent::AssertEvaluated {
                kind: AssertKind::Guard,
                passed: false,
                ..
            },
        )
    });
    assert!(
        guard_fail,
        "guard failure must emit AssertEvaluated(Guard,false): {events:#?}"
    );

    // The subsequent `Assert::check` is unreached: only ONE assert evaluated.
    let assert_count = events
        .iter()
        .filter(|e| matches!(e, MetaEvent::AssertEvaluated { .. }))
        .count();
    assert_eq!(
        assert_count, 1,
        "the body aborts at the guard; the trailing assert is unreached: {events:#?}",
    );

    // TestFailed carries the fatal violation in its failed list.
    let failed = events
        .iter()
        .find_map(|e| match e {
            MetaEvent::TestFailed { failed, .. } => Some(failed.clone()),
            _ => None,
        })
        .expect("guard violation must produce TestFailed");
    assert_eq!(failed.len(), 1, "the single failure is the guard violation");
    assert_eq!(
        failed[0].kind,
        AssertKind::Guard,
        "marked as a guard failure"
    );
}

#[test]
fn r1_gating_fixture_trap_on_assertviolation_reconciles_clean() {
    // The R1 gating fixture (`docs/impl/runtime/R1-executor-core.md`): a
    // failing `Assert::guard` fires `trap<AssertViolation>`. Run
    // `guard_violation_aborts`, declare the trap, and confirm the
    // reconciliation has no untrapped failures and no unconsumed traps.
    let events = run_assertions_test("guard_violation_aborts");
    let traps = vec![Trap::AssertViolation {
        predicate_substring: Some("1 == 2".to_owned()),
    }];
    let report = reconcile_traps(traps, &events);
    assert!(
        report.is_clean(),
        "trap reconciliation must consume the guard violation cleanly: {report:?}",
    );
}

#[test]
fn r1_passing_test_reconciles_with_no_traps_and_no_failures() {
    // The other half of the gating fixture: a passing assert yields a clean
    // stream. With no traps declared, reconciliation is clean iff no failure
    // ever fired.
    let events = run_assertions_test("arithmetic_holds");
    let report = reconcile_traps(vec![], &events);
    assert!(
        report.is_clean(),
        "a passing test has nothing to reconcile against: {report:?}",
    );
}

#[test]
fn r1_untrapped_guard_violation_is_flagged() {
    // The strict-exhaustiveness rule from `docs/compiler-level-testing.md`:
    // a fired failure without a matching trap is *untrapped*, and the suite
    // fails. We don't declare a trap, so the violation must surface.
    let events = run_assertions_test("guard_violation_aborts");
    let report = reconcile_traps(vec![], &events);
    assert!(!report.is_clean());
    assert_eq!(report.untrapped_failures.len(), 1);
    assert_eq!(report.untrapped_failures[0].kind, AssertKind::Guard);
}

/// Every corpus app must be reachable from the repo and conform to the
/// `tests/corpus/<app>/Main.ck` shape every corpus test relies on. New apps
/// added to this list need a matching `#[test]` above (positive or negative)
/// so they actually exercise the pipeline.
#[test]
fn every_listed_corpus_app_has_a_main_file() {
    for app in ["noop", "helloWorld", "invalid-actor-body", "assertions"] {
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
