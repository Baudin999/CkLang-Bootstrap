//! End-to-end runs of the real CkLang corpus apps under `tests/corpus/`.
//!
//! Each app under that tree is a permanent contract: it must always load and
//! run cleanly through whichever order of the runtime cascade is currently
//! built. The assertions ratchet *up* as the runtime grows — today, with the
//! order-1 substrate and trivial behavior, a corpus app's `actor Main` is
//! observable as `ActorSpawned` → `ActorDespawned { Normal }`; later, when
//! the evaluator (order 2) and effects land, this test gets to assert on the
//! body's effect-call meta events too.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ck_cktest::{
    Trap, TrapLine, diagnostics_to_traps, parse_trap_lines, reconcile_diagnostic_traps,
    reconcile_traps,
};
use ck_driver::app::{load_diagnostics, run_actor, run_test};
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

// ===========================================================================
// Corpus diagnostics: one role-aware, ratcheting surface.
//
// (Design: repo-root `corpus_diagnostics.md`.) A corpus app is a *folder* of
// real CkLang written in the full intended language; today's front-end is
// unfinished, so compiling it provokes diagnostics. The gap is declared per app
// in a co-located `trap.md` and reconciled **both ways** (strict-exhaustive)
// so it can only shrink, never silently drift. This is the single corpus
// surface: `corpus_apps_match_their_trap_md` (gate mode, under `cargo test`)
// and `corpus_inspect` (inspect mode, under `scripts/test.sh --corpus`) share
// one classify → run → lower core, so they cannot disagree. It replaces the
// retired parser-only smoke (`ck_parser/tests/corpus.rs`), which parsed every
// file (including non-modules) and never failed.
// ===========================================================================

/// `tests/corpus/<app>/`.
fn corpus_dir(app: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(app)
}

/// The role a corpus file plays, decided by **name alone** (`corpus_diagnostics`
/// §3 · tests/corpus/README.md). Only [`FileRole::Module`] files are handed to
/// the module front-end; the classifier is the single gate that stops a
/// non-module — the config DSL, a flat `.env`, the manifest — from ever being
/// module-parsed, which is what produced the spurious `E0009`-on-config noise
/// in the retired smoke.
#[derive(Debug, PartialEq, Eq)]
enum FileRole {
    /// `PascalCase.ck` / `PascalCase.ckh` — a module; runs the full pipeline.
    Module,
    /// `config.*.ck` — the config DSL; skipped until a config parser exists.
    Config,
    /// `.env.*` — flat `KEY=VALUE`, not CkLang.
    Env,
    /// `project.ck` — the manifest; covered by loader tests, not here.
    Manifest,
}

/// Classify a file by name. Returns `None` for non-source files (`trap.md`,
/// `README.md`, …). Config/env/manifest are matched before the `PascalCase`
/// module rule so `config.dev.ck` and `project.ck` never fall through to it.
fn classify(file_name: &str) -> Option<FileRole> {
    if file_name == "project.ck" {
        return Some(FileRole::Manifest);
    }
    if file_name.starts_with(".env") {
        return Some(FileRole::Env);
    }
    let ext = Path::new(file_name).extension().and_then(|e| e.to_str());
    if file_name.starts_with("config.") && ext == Some("ck") {
        return Some(FileRole::Config);
    }
    let module_ext = matches!(ext, Some("ck" | "ckh"));
    let pascal = file_name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase());
    (module_ext && pascal).then_some(FileRole::Module)
}

/// The [`FileRole::Module`] files in `dir`, sorted by name. Each is one unit
/// the single-file front-end is handed on its own today; when closure
/// resolution lands, multi-file apps load as a folder and these become the
/// per-file keys of their `trap.md`.
fn module_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read corpus dir {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            matches!(
                p.file_name().and_then(|s| s.to_str()).and_then(classify),
                Some(FileRole::Module)
            )
        })
        .collect();
    out.sort();
    out
}

/// Parse a corpus `trap.md` into a per-module-file map of declared traps
/// (`corpus_diagnostics` §4). The machine-read part is, **per module file**, a
/// `### <File>` heading followed by a ```` ```trap ```` fenced block whose lines
/// use the exact `.cktest` `# trap` grammar (`E####: line, col`, parsed by the
/// shared [`parse_trap_lines`]). An empty block under a heading declares
/// "checked, currently clean". All prose — and any non-`trap` fenced block — is
/// ignored, so examples can be shown without being read as data.
fn parse_trap_md(text: &str) -> Result<BTreeMap<String, Vec<TrapLine>>, String> {
    let mut map = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            // Consume the whole fenced block; only a ```trap one is data.
            let is_trap = trimmed.trim_start_matches('`').trim() == "trap";
            let mut body = String::new();
            for inner in lines.by_ref() {
                if inner.trim_start().starts_with("```") {
                    break;
                }
                body.push_str(inner);
                body.push('\n');
            }
            if is_trap {
                let Some(file) = current.clone() else {
                    return Err("```trap block has no preceding `### <File>` heading".to_string());
                };
                let declared = parse_trap_lines(&body)
                    .map_err(|e| format!("malformed trap block under `### {file}`: {e:?}"))?;
                if map.insert(file.clone(), declared).is_some() {
                    return Err(format!("duplicate `### {file}` trap block"));
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("### ") {
            current = Some(rest.trim().to_string());
        }
    }
    Ok(map)
}

/// Reconcile one app's `trap.md` against the diagnostics today's front-end
/// emits, **per module file, strict-exhaustive both ways**
/// (`ck_cktest::reconcile_diagnostic_traps`, the same engine `.cktest` `# trap`
/// blocks use). Returns the list of mismatch descriptions (empty = clean) so
/// the gate can report every failing file across every app at once:
///
/// - a declared trap that no longer fires (the compiler grew) surfaces as
///   `unfired` — ratchet `trap.md` *down*;
/// - a diagnostic with no matching trap (a regression, or new intended-language
///   surface the slice now reaches) surfaces as `untrapped` — declare or fix it.
///
/// An app with no `trap.md` must compile clean (every module file: zero
/// diagnostics). A `### <file>` heading naming an absent module is stale and
/// fails.
fn reconcile_app(app: &str) -> Vec<String> {
    let dir = corpus_dir(app);
    let trap_md = dir.join("trap.md");
    let declared = if trap_md.is_file() {
        match std::fs::read_to_string(&trap_md) {
            Ok(text) => match parse_trap_md(&text) {
                Ok(map) => map,
                Err(e) => return vec![format!("`{app}/trap.md`: {e}")],
            },
            Err(e) => return vec![format!("`{app}/trap.md` unreadable: {e}")],
        }
    } else {
        BTreeMap::new()
    };

    let mut failures = Vec::new();
    let mut seen = BTreeSet::new();
    for path in module_files(&dir) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("?")
            .to_string();
        seen.insert(name.clone());
        let actual = match load_diagnostics(&path) {
            Ok((src, diags)) => diagnostics_to_traps(&diags, &src),
            Err(err) => {
                failures.push(format!(
                    "`{app}/{name}`: front-end errored before diagnostics:\n{err}"
                ));
                continue;
            }
        };
        // A module file with diagnostics but no `### <file>` heading reconciles
        // against an empty list — every diagnostic surfaces as `untrapped`.
        let want = declared.get(&name).cloned().unwrap_or_default();
        let report = reconcile_diagnostic_traps(&want, &actual);
        if !report.is_clean() {
            failures.push(format!(
                "`{app}/{name}`: trap.md does not match the front-end's diagnostics.\n  \
                 unfired  (declared but NO LONGER emitted — ratchet trap.md down): {:?}\n  \
                 untrapped (emitted but NOT declared — add to trap.md, or it's a regression): {:?}",
                report.unfired, report.untrapped,
            ));
        }
    }
    for declared_file in declared.keys() {
        if !seen.contains(declared_file) {
            failures.push(format!(
                "`{app}/trap.md` declares traps for `{declared_file}`, which is not a module file in the app",
            ));
        }
    }
    failures
}

/// How each `tests/corpus/` folder is covered today (`corpus_diagnostics` §6).
/// **Every** folder is named here — "uncovered" is never silent (the
/// `coverage_manifest_names_every_corpus_folder` test enforces it). Onboarding
/// a reconciled app is one entry here plus its `trap.md`, never a new `#[test]`.
enum Coverage {
    /// Trap-gated by [`reconcile_app`] in `corpus_apps_match_their_trap_md`
    /// (no `trap.md` ⇒ must compile clean).
    Reconciled,
    /// Not yet trap-gated; the string is the blocker, so review sees exactly
    /// why and the transition to `Reconciled` is a one-line manifest edit.
    Parked(&'static str),
}

const COVERAGE: &[(&str, Coverage)] = &[
    ("helloWorld", Coverage::Reconciled),
    ("noop", Coverage::Reconciled),
    ("greeter", Coverage::Reconciled),
    (
        "counter",
        Coverage::Parked(
            "single-file, but its actor-messaging surface (`send`/`receive`/`data` variants) \
             isn't fully parsed yet (E0062/E0063/E0048/E0052/E0055) and the diagnostics need \
             gap-vs-defect triage (corpus_diagnostics §7) before trapping — best next onboard",
        ),
    ),
    (
        "calc",
        Coverage::Parked(
            "multi-file (.ckh/.ck pair): needs closure resolution; single-file load would \
             manufacture cross-module noise, not real gaps",
        ),
    ),
    (
        "route",
        Coverage::Parked("multi-file (3 modules + headers): needs closure resolution"),
    ),
    (
        "todo",
        Coverage::Parked("multi-file (contract/app/provider): needs closure resolution"),
    ),
    (
        "assertions",
        Coverage::Parked(
            "order-2 runtime app; gated by the assertions runtime #[test]s in this file, \
             not by trap.md",
        ),
    ),
    (
        "invalid-actor-body",
        Coverage::Parked(
            "negative load test; gated by invalid_actor_body_corpus_app_must_fail_to_load, \
             not by trap.md",
        ),
    ),
    // stdlib is not a runnable app, but the point of having it in the corpus is
    // to answer "does it compile" — so it is reconciled at full front-end depth,
    // not merely parsed. It is mostly self-contained (most modules resolve clean
    // single-file), so single-file reconciliation is real signal rather than the
    // cross-module noise that parks the example apps; the few genuine gaps
    // (intrinsic bodies, the Memory closure ref, the builtin-Assert duplication)
    // are declared in stdlib/trap.md and ratchet away as the compiler grows.
    ("stdlib", Coverage::Reconciled),
    (
        "types",
        Coverage::Parked("type-system corpus, not a runnable app; no trap gate yet"),
    ),
];

#[test]
fn corpus_apps_match_their_trap_md() {
    // One data-driven sweep over every Reconciled app: each app's expected
    // diagnostics live in its own `trap.md`; the reconciliation is identical
    // for all. As the compiler matures the trap.md files shrink; when one
    // empties, its app compiles clean and its runtime test ratchets up to
    // assert behavior (e.g. `helloWorld` → the logged "hello, world" line).
    let failures: Vec<String> = COVERAGE
        .iter()
        .filter(|(_, cov)| matches!(cov, Coverage::Reconciled))
        .flat_map(|(app, _)| reconcile_app(app))
        .collect();
    assert!(
        failures.is_empty(),
        "corpus trap reconciliation failed for {} file(s):\n\n{}",
        failures.len(),
        failures.join("\n\n"),
    );
}

#[test]
fn coverage_manifest_names_every_corpus_folder() {
    // No silent caps (corpus_diagnostics §5): a folder that exists but is not in
    // COVERAGE is invisible debt, and a COVERAGE entry for a folder that no
    // longer exists is stale. Both fail here, so the manifest stays honest.
    let root = repo_root().join("tests").join("corpus");
    let on_disk: BTreeSet<String> = std::fs::read_dir(&root)
        .expect("read tests/corpus")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let listed: BTreeSet<&str> = COVERAGE.iter().map(|(a, _)| *a).collect();

    let unlisted: Vec<&String> = on_disk
        .iter()
        .filter(|d| !listed.contains(d.as_str()))
        .collect();
    assert!(
        unlisted.is_empty(),
        "every corpus folder must be named in COVERAGE (no silent caps); unlisted: {unlisted:?}",
    );
    let stale: Vec<&str> = listed
        .iter()
        .copied()
        .filter(|a| !on_disk.contains(*a))
        .collect();
    assert!(
        stale.is_empty(),
        "COVERAGE names folders that do not exist on disk: {stale:?}",
    );
}

/// Inspect mode (`scripts/test.sh --corpus[:NAME[:FILE]]`): role-aware,
/// full-pipeline per-file diagnostic print for a human. Same classify → run →
/// lower core as the gate, so the two cannot disagree. Opt-in via `#[ignore]`;
/// the filter is `CK_CORPUS_FILTER` (`*`/empty = all apps, `NAME` = one app,
/// `NAME/File.ck` = one file). Non-module files are listed with their role so
/// "skipped" is visible rather than silent.
#[test]
#[ignore = "opt-in via scripts/test.sh --corpus"]
fn corpus_inspect() {
    let raw = std::env::var("CK_CORPUS_FILTER").unwrap_or_default();
    let raw = raw.trim();
    let (app_filter, file_filter) = match raw.split_once('/') {
        Some((a, f)) => (a, Some(f)),
        None => (raw, None),
    };
    let apps: Vec<&str> = COVERAGE
        .iter()
        .map(|(a, _)| *a)
        .filter(|a| app_filter.is_empty() || app_filter == "*" || *a == app_filter)
        .collect();
    assert!(
        !apps.is_empty(),
        "CK_CORPUS_FILTER={raw:?} matched no app in COVERAGE",
    );

    println!("\n--- corpus inspect ({} app(s)) ---", apps.len());
    for app in apps {
        let cov = COVERAGE.iter().find(|(a, _)| *a == app).map(|(_, c)| c);
        let tag = match cov {
            Some(Coverage::Reconciled) => "reconciled".to_string(),
            Some(Coverage::Parked(reason)) => format!("parked: {reason}"),
            None => "?".to_string(),
        };
        println!("\n# {app}  [{tag}]");
        let dir = corpus_dir(app);
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .filter_map(Result::ok)
            .map(|e| e.path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("?");
            if file_filter.is_some_and(|f| f != name) {
                continue;
            }
            match classify(name) {
                Some(FileRole::Module) => match load_diagnostics(&path) {
                    Ok((_, diags)) if diags.is_empty() => println!("  OK     {name}"),
                    Ok((src, diags)) => {
                        println!("  DIAGS  {name} ({} diagnostic(s))", diags.len());
                        for t in diagnostics_to_traps(&diags, &src) {
                            println!("           {t}");
                        }
                    }
                    Err(err) => {
                        println!("  ERR    {name} (front-end error, no spans):");
                        for l in err.lines() {
                            println!("           {l}");
                        }
                    }
                },
                Some(role) => println!("  skip   {name} [{role:?}]"),
                None => {}
            }
        }
    }
    println!("\n--- end corpus inspect ---\n");
}

#[test]
fn invalid_actor_body_corpus_app_must_fail_to_load() {
    // Negative companion to `noop`: the spawn body references an undeclared
    // name, so body resolution (N3) must fire **E0301** and the loader must
    // refuse to start. (`helloWorld` also fires E0301 today, but on the
    // unresolved stdlib `Log` effect — a trapped, ratcheting condition; this one
    // is a permanent garbage-body rejection.) If this test ever passes "Ok",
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
