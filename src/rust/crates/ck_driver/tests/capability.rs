//! The **capability matrix** gate: one fixture per (law, position) cell, each
//! declaring what the compiler does with that cell *today*.
//!
//! The four front-end stages each have a unit-granularity fixture tree
//! (`tests/lex`, `tests/parser`, `tests/resolve`, `tests/types`). The back half —
//! lowering, codegen, running — had only whole-program instruments: the corpus
//! apps (all-or-nothing, and `corpus.rs` is resolution-only so it cannot even see
//! a lowering failure) and the one-off `*_run.rs` gates. Which value-shape lowers
//! in which position was therefore discoverable only by writing a program and
//! hitting a wall.
//!
//! `tests/capability/` is that missing unit level. Each `.cktest` there is the
//! smallest program exercising exactly ONE cell, and carries a `# capability`
//! block naming the outcome:
//!
//! ```text
//! # capability
//!
//! lower: WithMutTarget
//! ```
//!
//! This binary walks the tree and reconciles declared against actual **strictly,
//! in both directions** — the same policy `reconcile_diagnostic_traps` applies to
//! `# trap`. A cell that starts *working* fails exactly as loudly as one that
//! breaks, so the declaration is updated in the same commit as the fix. That is
//! the point: the matrix is a ratchet, not a snapshot.
//!
//! **Failures are matched on the error VARIANT** (`ck_lower::LowerError::kind`,
//! the `ck_codegen::CodegenError` shape, the `E####` diagnostic codes) and never
//! on a substring of a rendered message. Rewording a diagnostic must not move a
//! cell.
//!
//! **Two tiers, chosen by what the compiler actually did — not by what the
//! fixture declared.** Every cell first goes through the ordinary compile path
//! in-process; a cell that stops at typecheck / lowering / codegen never touches
//! Docker. Only a cell that assembles an object goes on to link and run in the
//! shared `ck-test` container, because only then is there an exit code to
//! observe. A red cell that turns green therefore reports its *exact* new
//! `runs: <n>` line in the failure message.
//!
//! ONE test binary walks the whole tree — deliberately. `ck_driver` already links
//! a hundred-odd integration binaries; the matrix is data, and data does not need
//! a binary per row.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use ck_cktest::{Capability, parse, reconcile_capability};
use ck_codegen::{BackendOpt, CodegenError};
use ck_driver::compile::CompileError;
use ck_driver::run::RunError;

/// Every fixture must exercise exactly one cell, so the tree is small and each
/// row is readable. This is a floor, not a ceiling: it only guards against the
/// directory being silently emptied (a vacuous green).
const MIN_CELLS: usize = 10;

#[test]
fn capability_matrix_matches_the_compiler() {
    let root = repo_root();
    let fixtures = collect_fixtures(&root.join("tests").join("capability"));
    assert!(
        fixtures.len() >= MIN_CELLS,
        "the capability matrix has {} cell(s), fewer than the {MIN_CELLS} floor — \
         fixtures were deleted, not added",
        fixtures.len()
    );

    let stdlib = root.join("tests").join("corpus").join("stdlib");
    let mut failures = Vec::new();
    for path in &fixtures {
        if let Err(message) = check_cell(path, &stdlib) {
            failures.push(format!("--- {} ---\n{message}", rel(path, &root)));
        }
    }

    assert!(
        failures.is_empty(),
        "{n} capability cell(s) no longer match their declaration:\n\n{joined}",
        n = failures.len(),
        joined = failures.join("\n\n")
    );
}

/// Materialize one fixture as a project, observe what the compiler does with it,
/// and reconcile that against its `# capability` declaration.
fn check_cell(path: &Path, stdlib: &Path) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read failed: {e}"))?;
    let test = parse(&raw).map_err(|e| format!("parse: {e}"))?;
    let declared = test
        .capability
        .as_ref()
        .ok_or("fixture carries no `# capability` block; every cell must declare its outcome")?;
    if test.pages.is_empty() {
        return Err("fixture has no `# page:` blocks".into());
    }

    let app = TempApp::materialize(path, &test)?;
    let actual = observe(app.dir(), stdlib, app.work_key())?;
    let recon = reconcile_capability(declared, &actual);
    if recon.is_clean() {
        Ok(())
    } else {
        Err(recon.report())
    }
}

/// Run the ordinary `ckc run` path over the materialized app and classify where
/// it stopped. The compile stages all run in-process; only a program that
/// assembles reaches the container.
fn observe(app: &Path, stdlib: &Path, work_key: &str) -> Result<Capability, String> {
    let outcome = ck_driver::run::run_project(
        app,
        stdlib,
        ck_driver::container::TEST_CONTAINER,
        work_key,
        BackendOpt::default(),
        false,
    );
    match outcome {
        Ok(run) => Ok(Capability::Runs(run.exit_code)),
        Err(RunError::Compile(CompileError::FrontEnd(rendered))) => front_end_codes(app, stdlib)
            .ok_or_else(|| {
                format!(
                    "the front end rejected the cell, but the check pass reported no \
                     diagnostic to name it by. Rendered failure:\n{rendered}"
                )
            }),
        Err(RunError::Compile(CompileError::Lowering(e))) => Ok(Capability::Lower(e.kind().into())),
        Err(RunError::Compile(CompileError::Codegen(e))) => Ok(Capability::Codegen(
            // Two variants, matched structurally: the `# capability` name is the
            // variant, never a slice of the rendered message.
            match e {
                CodegenError::Unsupported(_) => "Unsupported",
                CodegenError::Backend(_) => "Backend",
            }
            .into(),
        )),
        Err(other) => Err(format!(
            "the cell stopped somewhere the matrix has no outcome form for — it is \
             neither a front-end, lowering, codegen, nor run result. Give it its own \
             `# capability` form rather than forcing it into an existing one:\n{other:?}"
        )),
    }
}

/// The diagnostic codes the full `ckc check` cascade (resolution + the type
/// checker) raises for the app — the identity a `typecheck:` line declares.
/// `None` when the cascade is clean, which contradicts a `FrontEnd` failure.
fn front_end_codes(app: &Path, stdlib: &Path) -> Option<Capability> {
    let (_, files) = ck_driver::app::closure_check_diagnostics(app, stdlib);
    let codes: Vec<String> = files
        .iter()
        .flat_map(|(_, _, diags)| diags.iter().map(|d| d.code.to_owned()))
        .collect();
    if codes.is_empty() {
        None
    } else {
        Some(Capability::typecheck(codes))
    }
}

/// A fixture's pages written out as a real project directory — the app the
/// compile path loads. Removed on drop, along with the run's work subdir.
struct TempApp {
    dir: PathBuf,
    work_key: String,
}

impl TempApp {
    /// Write every `# page:` block into a fresh directory, synthesizing the
    /// `project.ck` manifest when the fixture does not supply one (the cells are
    /// about language shapes, not about project boilerplate).
    fn materialize(path: &Path, test: &ck_cktest::CkTest) -> Result<Self, String> {
        static SEQ: AtomicU32 = AtomicU32::new(0);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("fixture has no file stem")?;
        let work_key = format!(
            "ck-capability-{}-{}-{stem}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(&work_key);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("create app dir: {e}"))?;

        let mut has_manifest = false;
        for page in &test.pages {
            let name = page.path.trim_start_matches('/');
            has_manifest |= name == "project.ck";
            let target = dir.join(name);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("create page dir: {e}"))?;
            }
            fs::write(&target, &page.source).map_err(|e| format!("write page {name}: {e}"))?;
        }
        if !has_manifest {
            let manifest = format!(
                "mod Project\n\nconst name: String = \"{stem}\"\nconst deps: List<String> = []\n"
            );
            fs::write(dir.join("project.ck"), manifest)
                .map_err(|e| format!("write project.ck: {e}"))?;
        }
        Ok(Self { dir, work_key })
    }

    fn dir(&self) -> &Path {
        &self.dir
    }

    fn work_key(&self) -> &str {
        &self.work_key
    }
}

impl Drop for TempApp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(ck_driver::run::work_dir_for(&self.work_key));
    }
}

fn collect_fixtures(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("cktest"))
        .collect();
    out.sort();
    out
}

/// A repo-relative path with `/` separators, for display.
fn rel(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The repo root: `CARGO_MANIFEST_DIR` is `<repo>/src/rust/crates/ck_driver`.
fn repo_root() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("repo root").to_path_buf();
    }
    p
}
