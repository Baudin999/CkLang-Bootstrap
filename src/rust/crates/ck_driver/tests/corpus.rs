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
use ck_driver::app::closure_diagnostics;
use ck_wire::{ActorId, DespawnReason, MetaEvent};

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

/// Compile + run one corpus actor app in the shared test container (the REAL
/// freestanding pipeline — FS8 upgraded these gates from the deleted `ck_rt`
/// in-memory model to compiled binaries), returning the decoded meta stream.
/// Panics on any compile/run failure — the corpus contract is that these apps
/// always pass.
fn run_corpus_main(app: &str) -> Vec<MetaEvent> {
    let dir = repo_root().join("tests").join("corpus").join(app);
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let work_key = format!("ck-corpus-{app}-{}", std::process::id());
    let outcome = ck_driver::run::run_project(
        &dir,
        &stdlib,
        ck_driver::container::TEST_CONTAINER,
        &work_key,
        ck_codegen::BackendOpt::default(),
        // Corpus apps run non-interactively (null stdin) — the historical path.
        false,
    )
    .unwrap_or_else(|err| panic!("corpus app `{app}` failed to run:\n{err}"));
    assert_eq!(outcome.exit_code, 0, "corpus app `{app}` exits clean");
    let events = read_meta_stream(&outcome.work_dir.join(ck_driver::meta::META_STREAM_FILE));
    let _ = std::fs::remove_dir_all(&outcome.work_dir);
    events
}

/// Poll the bind-mounted stream until the 5-event lifecycle decodes (or a
/// generous deadline elapses, returning what streamed so the shape assert
/// fails honestly).
fn read_meta_stream(path: &std::path::Path) -> Vec<MetaEvent> {
    let mut reader = ck_driver::meta::StreamReader::new(path);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut events = Vec::new();
    loop {
        events.extend(reader.poll());
        if events.len() >= 5 || std::time::Instant::now() >= deadline {
            return events;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The clean single-actor lifecycle every corpus actor emits (`FS7b`'s 5-event
/// stream, emitted by the lowered CkLang `Supervisor.ck` through `Meta.ck`):
/// root spawn → child spawn → clean despawn → `ArenaHighWater` →
/// `ArenaReclaimed`. The `kind` strings ship EMPTY (the declared `FS7b` residue
/// — the actor kind is not threaded into `Supervisor::run` yet) and are
/// asserted as such, never papered over.
fn assert_clean_lifecycle(events: &[MetaEvent], actor_name: &str) {
    let [boot, spawn, despawn, high_water, reclaimed] = events else {
        panic!(
            "expected 5 lifecycle events for `{actor_name}`, got {}: {events:#?}",
            events.len()
        );
    };

    assert_eq!(
        boot,
        &MetaEvent::ActorSpawned {
            actor: ActorId(0),
            kind: String::new(),
            parent: None,
        },
        "first event is the root supervisor's spawn (kind empty: FS7b residue)"
    );
    assert_eq!(
        spawn,
        &MetaEvent::ActorSpawned {
            actor: ActorId(1),
            kind: String::new(),
            parent: Some(ActorId(0)),
        },
        "second event spawns `{actor_name}`'s actor (kind empty: FS7b residue)"
    );
    assert_eq!(
        despawn,
        &MetaEvent::ActorDespawned {
            actor: ActorId(1),
            reason: DespawnReason::Normal,
        },
        "the trivial behavior runs to completion"
    );
    assert!(
        matches!(
            high_water,
            MetaEvent::ArenaHighWater {
                actor: ActorId(1),
                ..
            }
        ),
        "event 4 is the child's ArenaHighWater, got {high_water:?}"
    );
    assert_eq!(
        reclaimed,
        &MetaEvent::ArenaReclaimed { actor: ActorId(1) },
        "event 5 is the wholesale reclaim observation"
    );
}

#[test]
fn noop_corpus_app_loads_and_runs_main_through_a_clean_lifecycle() {
    let events = run_corpus_main("noop");
    assert_clean_lifecycle(&events, "Main");
}

// ===========================================================================
// Corpus diagnostics: one role-aware, ratcheting surface.
//
// (Design: repo-root `docs/impl/runtime-testing/corpus_diagnostics.md`.) A corpus app is a *folder* of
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
/// `stdlib` app itself); when the app under test **is** `stdlib`, its files
/// are the app-owned ones. Keyed by file name (unique within one app). The
/// single classify → run → lower core both [`reconcile_app`] (gate) and
/// [`corpus_inspect`] read.
fn app_actual_traps(app: &str) -> BTreeMap<String, Vec<TrapLine>> {
    let dir = corpus_dir(app);
    // Every app resolves against the ONE live stdlib (FS8); when the app
    // under test *is* `stdlib`, `app_root == stdlib_root` and its files are
    // the app-owned ones.
    let stdlib = corpus_dir(stdlib_for(app));
    let mut map = BTreeMap::new();
    for (path, src, diags) in closure_diagnostics(&dir, &stdlib) {
        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            map.insert(name.to_string(), diagnostics_to_traps(&diags, &src));
        }
    }
    map
}

/// The stdlib dir a corpus app reconciles against: the live `stdlib` — THE
/// stdlib since FS8 (`stdlib_old`, the libc link mode's set, was deleted with
/// the `ck_rt` crate).
///
/// The **stdlib dir itself** reconciles as its OWN closure (app ==
/// `stdlib_root`, no injection): it IS the stdlib, so injecting another copy
/// would duplicate every module (E0602) and effect (E0501).
fn stdlib_for(_app: &str) -> &'static str {
    "stdlib"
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

// The `primes_actor` stone is `corpus/primes`' sieve HOSTED IN AN ACTOR (so
// the run emits the meta-observed span a bare `fn main` cannot). Its five
// exact-value invariants — `count == 78498`, the top prime unmarked, a
// composite marked, 2 unmarked, 4 marked — are crash-or-clean guards, so a
// clean lifecycle (exit 0, spawn → despawn Normal) IS the proof every
// invariant held; a broken sieve raises `SieveBroken` and exits 101, which
// `run_corpus_main`'s exit-0 assert turns into a gate failure.
#[test]
fn primes_actor_corpus_app_sieves_a_million_through_a_clean_lifecycle() {
    let events = run_corpus_main("primes_actor");
    assert_clean_lifecycle(&events, "Main");
}
