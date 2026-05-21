//! Backing state for the `.cktest` runner pane.
//!
//! Discovery walks `tests/**/*.cktest` from the workspace root once at
//! startup. Each `Fixture` carries the on-disk text plus the most recent
//! run result. The pane reads + mutates this registry; nothing else does.

use std::fs;
use std::path::{Path, PathBuf};

use ck_cktest::{
    CkTest, ExpectedKind, ExpectedSection, RenderedSections, parse as parse_cktest, render,
};

/// One row in the fixture list.
#[derive(Debug)]
pub struct Fixture {
    /// Path relative to the workspace root (e.g. `tests/lex/foo.cktest`).
    pub display_path: String,
    pub parsed: Result<CkTest, String>,
    pub last_run: Option<FixtureRun>,
}

/// Outcome of running a single fixture: per-`# expected:` section,
/// whether the actual rendered output matches the expected body.
#[derive(Debug)]
pub struct FixtureRun {
    pub sections: Vec<SectionResult>,
    pub all_pass: bool,
}

#[derive(Debug)]
pub struct SectionResult {
    pub kind: ExpectedKind,
    pub expected: String,
    pub actual: String,
    pub pass: bool,
}

#[derive(Debug, Default)]
pub struct CktestRegistry {
    fixtures: Vec<Fixture>,
    selected: Option<usize>,
}

impl CktestRegistry {
    /// Discover all `.cktest` files under `tests_root`. Missing root or
    /// unreadable files are not fatal — each unreadable file surfaces in
    /// the registry as a `Fixture` with `parsed: Err("io: ...")` so the
    /// real cause reaches the pane instead of getting silently swallowed
    /// into an empty-input parse.
    #[must_use]
    pub fn discover(tests_root: &Path) -> Self {
        let mut paths = Vec::new();
        collect_paths(tests_root, &mut paths);
        paths.sort();
        let mut fixtures = Vec::with_capacity(paths.len());
        for abs in paths {
            let display = abs
                .strip_prefix(tests_root.parent().unwrap_or(tests_root))
                .map_or_else(
                    |_| abs.to_string_lossy().into_owned(),
                    |p| p.to_string_lossy().into_owned(),
                );
            let parsed = match fs::read_to_string(&abs) {
                Ok(text) => parse_cktest(&text).map_err(|e| e.to_string()),
                Err(e) => Err(format!("io: {e}")),
            };
            fixtures.push(Fixture {
                display_path: display,
                parsed,
                last_run: None,
            });
        }
        Self {
            fixtures,
            selected: None,
        }
    }

    pub fn fixtures(&self) -> &[Fixture] {
        &self.fixtures
    }

    pub fn select(&mut self, idx: usize) {
        if idx < self.fixtures.len() {
            self.selected = Some(idx);
        }
    }

    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Run one fixture; the result is stored on the fixture and returned
    /// by reference for immediate render. Skips with `None` if the
    /// fixture failed to parse.
    pub fn run(&mut self, idx: usize) -> Option<&FixtureRun> {
        let fixture = self.fixtures.get_mut(idx)?;
        let test = fixture.parsed.as_ref().ok()?.clone();
        let rendered = render(&test);
        let run = build_run(&test.expected, &rendered);
        fixture.last_run = Some(run);
        fixture.last_run.as_ref()
    }

    /// Run every fixture, mutating their `last_run`. Returns the count
    /// passing.
    pub fn run_all(&mut self) -> RunAllSummary {
        let mut n_pass = 0usize;
        let mut n_fail = 0usize;
        let mut n_skip = 0usize;
        for idx in 0..self.fixtures.len() {
            let Ok(test) = self.fixtures[idx].parsed.clone() else {
                n_skip += 1;
                continue;
            };
            let rendered = render(&test);
            let run = build_run(&test.expected, &rendered);
            if run.all_pass {
                n_pass += 1;
            } else {
                n_fail += 1;
            }
            self.fixtures[idx].last_run = Some(run);
        }
        RunAllSummary {
            passed: n_pass,
            failed: n_fail,
            skipped: n_skip,
        }
    }

    /// Return the source of the fixture's primary page so the editor
    /// can show it. Analysis (lex/parse/render) runs on the first page
    /// only, so loading the first page matches the round-trip the user
    /// is about to inspect. Secondary pages — if any — are not exposed
    /// here.
    pub fn load_into_buffer(&self, idx: usize) -> Option<String> {
        let fixture = self.fixtures.get(idx)?;
        let parsed = fixture.parsed.as_ref().ok()?;
        Some(
            parsed
                .pages
                .first()
                .map(|p| p.source.clone())
                .unwrap_or_default(),
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RunAllSummary {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
}

fn build_run(expected: &[ExpectedSection], rendered: &RenderedSections) -> FixtureRun {
    let mut sections = Vec::with_capacity(expected.len());
    let mut all_pass = true;
    for section in expected {
        let actual = rendered.get(section.kind).to_owned();
        let pass = actual == section.body;
        if !pass {
            all_pass = false;
        }
        sections.push(SectionResult {
            kind: section.kind,
            expected: section.body.clone(),
            actual,
            pass,
        });
    }
    // A fixture with no `# expected:` sections still passes structurally
    // (the parser already accepted it). The `all_pass` value reflects
    // section-level conformance; the empty case is trivially true.
    FixtureRun { sections, all_pass }
}

fn collect_paths(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_paths(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "cktest") {
            out.push(path);
        }
    }
}
