//! End-to-end runs of the real CkLang corpus apps under `tests/corpus/`.
//!
//! Each app under that tree is a permanent contract: it must always load and
//! run cleanly through whichever order of the runtime cascade is currently
//! built. The assertions ratchet *up* as the runtime grows — today, with the
//! order-1 substrate and trivial behavior, a corpus app's `actor Main` is
//! observable as `ActorSpawned` → `ActorDespawned { Normal }`; later, when the
//! codegen path (lowering → Cranelift → run) and effects land, this test gets
//! to assert on the body's effect-call meta events too.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ck_cktest::{TrapLine, diagnostics_to_traps, parse_trap_lines, reconcile_diagnostic_traps};
use ck_driver::app::{closure_diagnostics, run_actor};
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

/// The actual front-end traps for one app, **per module file**, loaded as a
/// project *closure*: the app's own files plus the injected `stdlib` unit, run
/// through `ck_load::load_project` + N2/link/N3 (`ck_driver::app::closure_diagnostics`).
/// This is the join L1–L6 built: cross-module floor refs (`Memory::*`, `Panic`)
/// and `.ckh`/`.ck` header pairs resolve against the merged closure instead of
/// failing as undeclared names the single-file front-end never linked. The
/// injected stdlib's *own* files are excluded (they reconcile under the
/// `stdlib_old` app); when the app under test **is** `stdlib_old`, its files are
/// the app-owned ones. Keyed by file name (unique within one app). The single classify → run
/// → lower core both [`reconcile_app`] (gate) and [`corpus_inspect`] read.
fn app_actual_traps(app: &str) -> BTreeMap<String, Vec<TrapLine>> {
    let dir = corpus_dir(app);
    // The old link mode resolves its stdlib from `stdlib_old/` during the
    // freestanding migration (`stdlib.md` §8); the near-empty `stdlib/` holds
    // only the live freestanding set. When the app under test *is* `stdlib_old`,
    // `app_root == stdlib_root` and its files are the app-owned ones. A
    // freestanding app resolves its floor from the LIVE `stdlib/` instead (it
    // calls a live-only unit, e.g. `Sys.ck`), so it reconciles against that set.
    let stdlib = corpus_dir(stdlib_for(app));
    let mut map = BTreeMap::new();
    for (path, src, diags) in closure_diagnostics(&dir, &stdlib) {
        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            map.insert(name.to_string(), diagnostics_to_traps(&diags, &src));
        }
    }
    map
}

/// Corpus apps that resolve against the **live** freestanding stdlib
/// (`tests/corpus/stdlib`) rather than the transitional `stdlib_old`. The
/// freestanding `fn main` vehicle resolves its floor from the live set
/// (`stdlib.md` §8); each app here calls a unit that lives ONLY in `stdlib/` and
/// so would be an unresolved-name diagnostic under `stdlib_old`.
///
/// Justified per CLAUDE.md allow-list discipline (one line each):
/// - `freestanding_write`: calls `Sys::write`, whose `Sys.ck`/`Sys.ckh` are in
///   the live `stdlib/` only (FS2). `freestanding_main` is intentionally NOT
///   here — its empty body references no live-only unit, so it reconciles clean
///   under `stdlib_old` unchanged.
/// - `freestanding_log`: `Log::info` dispatches to the **CkLang** `StdoutLog`
///   provider that lives in `stdlib/` (its `Sys::write`-bodied form, FS3), so it
///   reconciles against the live set the freestanding run resolves.
/// - `freestanding_mem`: calls `Memory::{os_acquire,os_release,handle_at,load,
///   store}`, promoted into the live `stdlib/` (FS4); reconciles against the
///   live set the freestanding run resolves.
/// - `let_log`: `Log::info` dispatches to the CkLang `StdoutLog` provider in
///   `stdlib/` (its `Sys::write`-bodied form), like `freestanding_log` — the R2a
///   `String`-`let` effect fixture reconciles against the live set.
/// - `freestanding_concat`: calls `Sys::write` (live-only) and its runtime
///   concat allocates through `Arena.ck`, which lives in `stdlib/` only (FS5).
/// - `arena_oom`: same live-only pair (`Sys::write` + the `Arena.ck` it
///   exhausts on purpose) — the FS5 OOM stone.
/// - `freestanding_crash_meta`: calls `Meta::crashed`, whose `Meta.ck`/`Meta.ckh`
///   (+ the `Sys::openat`/`Sys::write_bytes` leaves) live in the live `stdlib/`
///   only (FS6) — the meta-record emit gate.
/// - `freestanding_actor`: its actor lifecycle runs through `Supervisor.ck`
///   (+ `Arena.ck`, `Sys.ck`, and `FS7b`'s `Meta.ck` its lifecycle events
///   ride), all of which live in `stdlib/` only (`FS7a`/`FS7b`).
const LIVE_STDLIB_APPS: &[&str] = &[
    "freestanding_write",
    "freestanding_log",
    "freestanding_mem",
    "let_log",
    "freestanding_concat",
    "arena_oom",
    "freestanding_crash_meta",
    "freestanding_actor",
];

/// The stdlib dir name a corpus app reconciles against: the live `stdlib` for a
/// freestanding app ([`LIVE_STDLIB_APPS`]), else the transitional `stdlib_old`.
///
/// A **stdlib dir itself** reconciles as its OWN closure (app == `stdlib_root`, no
/// injection): it IS the stdlib, so injecting another would duplicate every module
/// (E0602) and effect (E0501). `stdlib_old` already lands here via the default; the
/// **live `stdlib`** must too, now that FS3 promoted `Log`/`StdoutLog` into it —
/// those units live (in different forms) in BOTH dirs during the two-link-mode
/// transition (`stdlib.md` §8: the libc apps need the `= intrinsic` `StdoutLog`
/// from `stdlib_old`; the freestanding fixture needs the CkLang one here), so
/// injecting `stdlib_old` into `stdlib` would collide on them.
fn stdlib_for(app: &str) -> &'static str {
    if app == "stdlib" || LIVE_STDLIB_APPS.contains(&app) {
        "stdlib"
    } else {
        "stdlib_old"
    }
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

    let actual_by_file = app_actual_traps(app);
    let mut failures = Vec::new();
    let mut seen = BTreeSet::new();
    for path in module_files(&dir) {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("?")
            .to_string();
        seen.insert(name.clone());
        // Absent from the closure map = the file emitted no diagnostics.
        let actual = actual_by_file.get(&name).cloned().unwrap_or_default();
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

/// Every app folder under `tests/corpus/`, sorted. The reconcile sweep and the
/// inspect print both iterate this directly — there is **no coverage manifest
/// and no "parked" state**. Every app is reconciled; a newly-added folder is
/// under the gate the moment it lands (it must compile clean or declare its gaps
/// in a `trap.md`). Directory iteration is the strongest form of "no silent
/// caps" (`corpus_diagnostics` §5/§6): nothing can be omitted, because nothing is
/// enumerated by hand. A multi-file app's cross-module `E0301` (today's
/// single-file loader can't see a sibling module) is *not* an excuse to park it
/// — it is a real compiler gap, declared in the app's `trap.md`, that ratchets
/// away when closure resolution lands.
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

#[test]
fn corpus_apps_match_their_trap_md() {
    // One data-driven sweep over **every** corpus app — no exemptions, no parked
    // state. Each app's expected diagnostics live in its own `trap.md`; the
    // reconciliation is identical for all. As the compiler matures the trap.md
    // files shrink; when one empties, its app compiles clean and its runtime test
    // ratchets up to assert behavior (e.g. `helloWorld` → the "hello, world"
    // line). An app that emits nothing ships no `trap.md` and is asserted clean.
    let failures: Vec<String> = corpus_apps()
        .iter()
        .flat_map(|app| reconcile_app(app))
        .collect();
    assert!(
        failures.is_empty(),
        "corpus trap reconciliation failed for {} file(s):\n\n{}",
        failures.len(),
        failures.join("\n\n"),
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
    let apps: Vec<String> = corpus_apps()
        .into_iter()
        .filter(|a| app_filter.is_empty() || app_filter == "*" || a == app_filter)
        .collect();
    assert!(
        !apps.is_empty(),
        "CK_CORPUS_FILTER={raw:?} matched no corpus app",
    );

    println!("\n--- corpus inspect ({} app(s)) ---", apps.len());
    for app in &apps {
        let dir = corpus_dir(app);
        let tag = if dir.join("trap.md").is_file() {
            "trap.md"
        } else {
            "clean (no trap.md)"
        };
        println!("\n# {app}  [{tag}]");
        // The same closure core the gate uses: each app-owned file's actual
        // traps, loaded as the app + injected stdlib unit.
        let actual_by_file = app_actual_traps(app);
        // Load the app's declared traps once so every module file can be
        // reconciled against them in-line: the inspect view answers
        // "were this file's diagnostics exhaustively trapped?", not "what
        // are they?" (the trap.md block already records the spans).
        let declared: BTreeMap<String, Vec<TrapLine>> = {
            let trap_md = dir.join("trap.md");
            if trap_md.is_file() {
                match std::fs::read_to_string(&trap_md)
                    .map_err(|e| e.to_string())
                    .and_then(|t| parse_trap_md(&t))
                {
                    Ok(map) => map,
                    Err(e) => {
                        println!("  ERR    trap.md unreadable/invalid: {e}");
                        BTreeMap::new()
                    }
                }
            } else {
                BTreeMap::new()
            }
        };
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
                Some(FileRole::Module) => {
                    let actual = actual_by_file.get(name).cloned().unwrap_or_default();
                    inspect_module(name, &actual, &declared);
                }
                Some(role) => println!("  skip   {name} [{role:?}]"),
                None => {}
            }
        }
    }
    println!("\n--- end corpus inspect ---\n");
}

/// Inspect-mode print for one module file: reconcile its diagnostics against the
/// app's declared traps and report **counts** (OK / MISS / ERR), not the raw
/// diagnostic list. `OK ... exhaustive` means every emitted diagnostic was
/// trapped and every declared trap fired; `MISS` lists only the mismatches.
fn inspect_module(name: &str, actual: &[TrapLine], declared: &BTreeMap<String, Vec<TrapLine>>) {
    let want = declared.get(name).cloned().unwrap_or_default();
    let report = reconcile_diagnostic_traps(&want, actual);
    let trapped = actual.len() - report.untrapped.len();
    if report.is_clean() {
        if actual.is_empty() {
            println!("  OK     {name}  (clean, no diagnostics)");
        } else {
            println!("  OK     {name}  ({trapped} trapped, exhaustive)");
        }
    } else {
        println!(
            "  MISS   {name}  ({trapped} trapped, {} untrapped, {} unfired)",
            report.untrapped.len(),
            report.unfired.len(),
        );
        for t in &report.untrapped {
            println!("           untrapped (emitted, not in trap.md): {t}");
        }
        for t in &report.unfired {
            println!("           unfired   (in trap.md, not emitted): {t}");
        }
    }
}

// -- assertions app: order-1 lifecycle ------------------------------------
//
// The `assertions` app carries three `test fn` fixtures (a passing soft assert,
// a failing soft assert, a fatal `Assert::guard`) that the tree-walker used to
// evaluate. The tree-walker is retired; execution is now solely the codegen
// path (lowering → Cranelift → run), which has not landed, so nothing runs
// those bodies yet. What stays observable today is the same order-1 lifecycle
// `noop` exercises: the empty `actor Main` boots, spawns, and despawns cleanly.
// The fixtures remain as forward-looking codegen targets.

#[test]
fn assertions_corpus_app_runs_main_through_a_clean_lifecycle() {
    let events = run_corpus_main("assertions");
    assert_clean_lifecycle(&events, "Main");
}

/// Corpus apps whose **runtime behavior** (not just diagnostics) is asserted by
/// a `#[test]` in this file. This is the runtime-coverage allow-list, and every
/// entry needs the one-line justification naming the test that drives it
/// (CLAUDE.md allow-list discipline). `runtime_coverage_is_exhaustive` turns it
/// into an error-level gate: a clean, runnable app missing from here fails the
/// build, and a stale or non-clean entry here fails too.
const RUNTIME_TESTED: &[&str] = &[
    // `noop_corpus_app_loads_and_runs_main_through_a_clean_lifecycle`.
    "noop",
    // `assertions_corpus_app_runs_main_through_a_clean_lifecycle`.
    "assertions",
    // `soft_assert_run::soft_asserts_emit_pass_and_fail_observations_non_fatally`
    // — the P2.1 `ckc test` gate (test-fn execution + soft `Assert` observation).
    "soft_asserts",
    // `record_fields_run::record_field_projections_pass_under_ckc_test` — the P2.2
    // gate (record construction + field projection asserted via `ckc test`).
    "record_fields",
    // `variants_run::bare_variants_compare_by_tag_under_ckc_test` — the P2.3 gate
    // (bare-variant construction + equality + variant record field via `ckc test`).
    "variants",
    // `lists_run::list_index_reads_pass_under_ckc_test` — the P2.4 gate (list-literal
    // construction + index-read, incl. `xs[0].field` on a list of records, via `ckc test`).
    "lists",
    // `string_eq_run::string_equality_passes_and_fails_under_ckc_test` — the P2.5 gate
    // (`String == String` byte comparison: passing literal/concat + a failing direction).
    "string_eq",
    // `mock_dispatch_run::effect_op_dispatches_to_bundled_mock_under_ckc_test` — the
    // E2 gate (a `test fn`'s effect-parameter op routes to the bundled `test { }`
    // mock, proven by the mock's soft assert firing via `ckc test`).
    "mock_dispatch",
    // `mock_state_run::mock_state_region_initializes_and_reads_under_ckc_test` — the
    // E3 gate (a bundled mock's initialized `state { }` region read by the op body
    // as a bare sibling and by the test via `param.field`, incl. `s.items[0]`).
    "mock_state",
    // `mock_mutate_run::mock_list_append_and_seed_run_under_ckc_test` — the E4 gate
    // (a bundled mock mutates a `List` state field via `.append` from empty +
    // executes a `seed fn` that clears it before the body, read back via `b.xs[i]`).
    "mock_mutate",
    // `mock_two_tests_run::two_tests_sharing_an_effect_run_with_isolated_state` —
    // the P2.6 shared-emission gate: TWO `test fn`s share a user fn + a mock op +
    // the effect region (no duplicate `ck_user_fn_*` / `ck_mock_state_*` symbol)
    // and each sees its OWN fresh mock state (a bleed flips one `xs[0]` assert).
    "mock_two_tests",
    // `greeter_two_tests_run::two_log_tests_share_greet_and_run_isolated` — the
    // exact user scenario: the greeter with TWO `Log` `test fn`s, both calling the
    // shared `greet` → `Log::info` (mutating the mock's `List<LogLine>`); both
    // compile into one object and each reads back its OWN captured line at index 0.
    "greeter_two_tests",
    // `freestanding_main_run::empty_fn_main_links_freestanding_and_exits_zero` —
    // the FS1 gate (`stdlib.md` §7/§8): the pinned bare `fn main() -> Unit {}`
    // links to a freestanding static ELF (empty NEEDED, no undefined symbols, no
    // libc/`ck_rt` symbols, low KB) that exits 0 in the Alpine container.
    "freestanding_main",
    // `freestanding_write_run::fn_main_writes_a_literal_freestanding_and_exits_zero`
    // — the FS2 gate (`stdlib.md` §8): a `fn main` calling `Sys::write(1, <literal>)`
    // prints those exact bytes via a compiler-emitted `write`(1) syscall, links
    // freestanding (empty NEEDED, no undefined/libc/`ck_rt` symbols, low KB), exit 0.
    "freestanding_write",
    // `freestanding_log_run::fn_main_logs_via_cklang_provider_freestanding_and_exits_zero`
    // — the FS3 gate (`stdlib.md` §8, the payoff): `fn main` calling
    // `Log::info("Hello, world")` dispatches to the real CkLang `StdoutLog`
    // provider (`Sys::write(1, msg)`), prints those exact bytes via one
    // compiler-emitted `write`(1) syscall, links freestanding (empty NEEDED, no
    // undefined/libc/`ck_rt` symbols, low KB), exit 0.
    "freestanding_log",
    // `freestanding_mem_run::fn_main_round_trips_memory_freestanding` — the FS4
    // gate (`stdlib.md` §8, the Memory floor): a `-> Int` `fn main` mmaps a
    // region, stores then loads `42` through the machine-op leaves (exit code ==
    // the loaded value), and munmaps — links freestanding (empty NEEDED, no
    // undefined/libc/`ck_rt` symbols, low KB), exit 42.
    "freestanding_mem",
    // `let_int_run::fn_main_binds_and_returns_int_lets_freestanding` — the R2a
    // gate, value half (`stdlib.md` §9.5): a `-> Int` `fn main` binds integer
    // locals with `let` (incl. a dependent `let b = a + 22`) and returns the
    // value; freestanding, exit 42 (via `emit_block_value`, the value walker).
    "let_int",
    // `let_log_run::fn_main_binds_a_string_let_and_logs_it_freestanding` — the R2a
    // gate, effect half: a `-> Unit` `fn main` binds a `String` `let` and reads it
    // back as a `Log::info` argument through `emit_effect`; prints the bound bytes
    // freestanding (one `write`(1) syscall via `StdoutLog`), exit 0.
    "let_log",
    // `match_bool_run::fn_main_bool_match_branches_freestanding` — the R2b gate,
    // Bool half (`stdlib.md` §9.5, the branch primitive): a `-> Int` `fn main`
    // whose tail `match` branches on a `Bool` scrutinee (`a > b`) through literal
    // `true` / `false` arms (Cranelift `brif` + merge param); freestanding, exit 42.
    "match_bool",
    // `match_int_run::fn_main_int_match_dispatches_freestanding` — the R2b gate,
    // Int half: a `-> Int` `fn main` dispatches a `let`-bound `Int` scrutinee on
    // int-literal arms plus a wildcard catch-all (`icmp eq` + merge param);
    // freestanding, exit 42.
    "match_int",
    // `match_variant_run::fn_main_variant_match_dispatches_freestanding` — the R2d
    // gate, bare-variant arms (`stdlib.md` §9.5): a `-> Int` `fn main` dispatches a
    // bare-variant scrutinee (`Color`, one P2.3 tag word) through variant-head arms
    // (`Color::Red`/`Green`/`Blue`, `icmp eq` scrutinee-tag vs the driver-resolved
    // arm tag + merge param) over the exhaustive closed set; freestanding, exit 42.
    "match_variant",
    // `match_guard_run::fn_main_guard_falls_through_freestanding` — the R2d gate,
    // `when` guards: a `-> Int` `fn main` whose `match` carries a guarded binder arm
    // (`x when x > 10 -> 1`) plus a wildcard cover; a false guard falls through to
    // the next arm. `classify(20) + classify(5)` = `1 + 42` proves BOTH the
    // guard-TRUE body and the guard-FALSE fall-through; freestanding, exit 43.
    "match_guard",
    // `let_destructure_run::fn_main_destructures_a_record_and_returns_the_sum_freestanding`
    // — the R2c-cg gate (`stdlib.md` §9.5): a `-> Int` `fn main` destructures a
    // record with an irrefutable `let Point { x, y } = Point { .. }` and returns
    // `x + y`; each field projected into its pun binder via the P2.2 layout;
    // freestanding, exit 42.
    "let_destructure",
    // `let_destructure_run::fn_main_destructures_past_a_wide_string_field_freestanding`
    // — the R2c-cg offset-correctness gate: `let Tagged { label, lo, hi } = ..`
    // destructures the two `Int` fields PAST a leading wide `String` field, proving
    // the projection offsets are computed correctly past a 16-byte slot;
    // freestanding, exit 42.
    "let_destructure_wide",
    // `with_update_run::fn_main_with_updates_a_record_and_returns_the_sum_freestanding`
    // — the LC3 gate (`lowering.md` §4, the snake Rung-1 `with_update` stone): a
    // `-> Int` `fn main` builds a record, `with`-updates a field PAST its wide
    // `String` field (copy-override — the base stays untouched), and projects
    // fields back; the whole chain desugars in the pass to `FrameAlloc` /
    // `Load` / `Store` primitives; freestanding, exit 42.
    "with_update",
    // `match_payload_run::fn_main_destructures_a_payload_variant_freestanding` —
    // the LC5 gate (`lowering.md` §4, the snake Rung-0 `match_payload` stone): a
    // `-> Int` `fn main` constructs `Maybe::Some(42)` as a TAGGED RECORD
    // (`FrameAlloc(union size)` + `Store` tag + `Store` payload — variants ARE
    // records) and destructures it in a payload `match` (tag `Load` + `Eq`
    // branch, payload-slot `Load` into the binder); freestanding, exit 42.
    "match_payload",
    // `generic_id_run::fn_main_monomorphizes_a_generic_fn_at_two_types_freestanding`
    // — the LC6 gate (`lowering.md` §4, monomorphization): ONE generic template
    // (`fn pick<T>(x: T) -> T`) stamped at TWO manifest instantiations
    // (`::<Int>` and `::<Suit>`, a bare-variant union), each call site
    // targeting its own specialized copy — turbofish-pinned only, arguments
    // never pin (plan.md §5); freestanding, exit 42.
    "generic_id",
    // `defer_runs_run::defers_run_in_reverse_order_at_the_normal_exit` — the LC10
    // `defer` gate (`lowering.md` §4): two defers run at the normal scope exit in
    // REVERSE registration order — `(1 + 20) * 2 = 42`; freestanding, exit 42.
    "defer_runs",
    // `raise_trap_run::a_raise_runs_the_defer_and_is_trapped_by_type` — the LC10
    // raise/trap gate (`decisions-error-and-type-model.md` §0): a `Panic::raise`
    // breaks the stack, runs the raising frame's defer on the propagation path,
    // and lands in the caller's `trap(e: BoomErr)` (dispatch by error type),
    // whose handler converts it to a value; freestanding, exit 42.
    "raise_trap",
    // `raise_crash_run::an_untrapped_raise_crashes_the_actor_and_the_meta_stream_records_why`
    // — the LC10 crash gate (§0 lock: a crash is a VALID outcome provided the
    // supervisor observes it and the meta stream records why): the untrapped
    // raise exits 101 with `ActorCrashed` + `ActorDespawned { Crashed }`
    // streamed, arena reclaimed; `FS7b` twin: `freestanding_actor_events_run`.
    "raise_crash",
    // `freestanding_concat_run::fn_main_concats_at_runtime_freestanding_and_exits_zero`
    // — the FS5-Arena headline gate (`stdlib.md` §8, plan.md §3 row 8): the FIRST
    // runtime String construction in a freestanding binary — `"Hi, " + "ck"`
    // allocates through the CkLang `Arena.ck` (the pass retargets the concat's
    // allocation to `Call(Arena::alloc)`; the entry installs the arena first);
    // prints `Hi, ck`, exit 0, empty NEEDED/`nm -u`, no `ck_rt` symbols.
    "freestanding_concat",
    // `arena_oom_run::arena_exhaustion_raises_and_crashes_with_the_oom_report` —
    // the FS5-Arena OOM gate: doubling a runtime String past the fixed
    // 65536-byte region fires `Arena.ck`'s REAL `Panic::raise(OutOfMemory…)`;
    // untrapped, it propagates to the freestanding entry boundary — stderr
    // carries `OutOfMemory::Exhausted: <hint>`, exit 101, no stdout.
    "arena_oom",
    // `freestanding_crash_meta_run::fn_main_emits_a_host_readable_meta_record_freestanding`
    // — the FS6 gate (`stdlib.md` §8, plan.md §3 row 9): `fn main` calls the
    // CkLang meta floor `Meta::crashed(7)`, which `openat`s the run's
    // `meta.stream` and frames one `ActorCrashed` wire record (tag 10) with
    // `Memory::store` word writes + `Sys::write_bytes`; the host decodes it with
    // the UNCHANGED reader (bit-compatible with `ck_rt::wire`), freestanding.
    "freestanding_crash_meta",
    // `freestanding_actor_run::actor_spawn_runs_freestanding_via_the_cklang_supervisor`
    // — the FS7a gate (`stdlib.md` §8, plan.md §3 row 10): a trivial actor's
    // spawn body is hoisted as the compiled behavior and driven by the CkLang
    // `Supervisor::run` (install/adopt the arena → `CallIndirect` the behavior
    // → evict/release via `defer`), freestanding — correct stdout, exit 0,
    // mmap+munmap compiled in, no `ck_rt` symbols. `FS7b`'s
    // `freestanding_actor_events_run.rs` gates the same run's meta substrate —
    // the `Meta.ck` 5-event stream, shape-diffed against the libc actor's.
    "freestanding_actor",
];

/// Disk-derived runtime-coverage gate. The corpus app set comes from
/// [`corpus_apps`] (the directory listing), never a hand-kept list, so a new app
/// is under the gate the moment it lands. The contract, for every app on disk:
///
/// - **runnable** = it has a `Main.ck` entry; **clean** = it ships no `trap.md`.
/// - A clean, runnable app MUST appear in [`RUNTIME_TESTED`] — emptying a
///   `trap.md` cannot silently leave a runnable app un-run (the silent cap this
///   replaces: the retired hand-typed 3-app list over 11 apps on disk).
/// - Every [`RUNTIME_TESTED`] entry must exist on disk, be clean (a runtime test
///   asserts against a finished front-end, so the app may not still declare a
///   `trap.md`), and have a readable `Main.ck`.
///
/// Apps without a `Main.ck` are library units (e.g. `stdlib_old`, `types`); they are
/// diagnostics-only by construction and carry no runtime obligation here.
#[test]
fn runtime_coverage_is_exhaustive() {
    let apps = corpus_apps();
    let tested: BTreeSet<&str> = RUNTIME_TESTED.iter().copied().collect();
    let mut failures = Vec::new();

    // No stale entries: every RUNTIME_TESTED app exists on disk.
    for app in &tested {
        if !apps.iter().any(|a| a == app) {
            failures.push(format!(
                "`RUNTIME_TESTED` lists `{app}`, which is not a corpus app on disk",
            ));
        }
    }

    for app in &apps {
        let runnable = corpus_main(app).is_file();
        let clean = !corpus_dir(app).join("trap.md").is_file();
        let is_tested = tested.contains(app.as_str());

        // A clean, runnable app with no runtime test is the silent cap we forbid.
        if clean && runnable && !is_tested {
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
