//! `.cktest` conformance harness.
//!
//! Scans every `.cktest` file under the repo's top-level `tests/`, parses
//! it, runs the v0 compiler pipeline over its `# page:` blocks, and asserts
//! the result matches the fixture's `# expected: tokens` and
//! `# expected: diagnostics` sections byte-for-byte.
//!
//! Bless mode (`CK_BLESS=1 cargo test`) rewrites every fixture with the
//! freshly-rendered output instead of asserting. Workflow:
//!
//!   1. Write `tests/<topic>/<name>.cktest` with `# page:` blocks only.
//!   2. `CK_BLESS=1 cargo test --test conformance` — fixture gains its
//!      `# expected:` sections.
//!   3. Eyeball the generated sections; if correct, commit both source +
//!      expected. Drift later fails the test loudly.
//!
//! Per `docs/compiler-level-testing.md` the eventual replacement is
//! structural `Testing::trap` calls inside `# tests` blocks. That requires
//! the parser, name resolver, and effect resolver to land first — until
//! then, snapshot-style `# expected:` is the v0 surface.

use std::fs;
use std::path::{Path, PathBuf};

use ck_cktest::{ExpectedKind, parse, render, render_blessed};

#[test]
fn cktest_fixtures_match_goldens() {
    let bless = std::env::var_os("CK_BLESS").is_some();
    let tests_root = repo_root().join("tests");

    let fixtures = collect_fixtures(&tests_root);
    assert!(
        !fixtures.is_empty(),
        "no .cktest fixtures under {tests_root:?}; add one in tests/lex/, tests/parser/, etc."
    );

    let mut failures = Vec::new();
    for path in &fixtures {
        if let Err(msg) = check_one(path, bless) {
            failures.push(format!("--- {} ---\n{msg}", path.display()));
        }
    }

    assert!(
        failures.is_empty(),
        "{n} fixture(s) failed{hint}:\n\n{joined}",
        n = failures.len(),
        hint = if bless { " during bless" } else { "" },
        joined = failures.join("\n\n")
    );
}

fn check_one(path: &Path, bless: bool) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read failed: {e}"))?;
    let test = parse(&raw).map_err(|e| format!("parse: {e}"))?;

    if test.pages.is_empty() {
        return Err("fixture has no `# page:` blocks".into());
    }

    if bless {
        let blessed = render_blessed(&test);
        if blessed != raw {
            fs::write(path, &blessed).map_err(|e| format!("write failed: {e}"))?;
        }
        return Ok(());
    }

    let actual = render(&test);
    let mut issues = Vec::new();

    let has_tokens = test.expected.iter().any(|s| s.kind == ExpectedKind::Tokens);
    let has_diags = test
        .expected
        .iter()
        .any(|s| s.kind == ExpectedKind::Diagnostics);
    if !has_tokens {
        issues.push("missing required `# expected: tokens` section".into());
    }
    if !has_diags {
        issues.push("missing required `# expected: diagnostics` section".into());
    }

    for section in &test.expected {
        let actual_body = actual.get(section.kind);
        if actual_body != section.body {
            issues.push(format!(
                "`# expected: {kind}` mismatch (run with CK_BLESS=1 to update)\n\
                 --- expected ---\n{expected}--- actual ---\n{actual}---",
                kind = section.kind,
                expected = section.body,
                actual = actual_body,
            ));
        }
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join("\n"))
    }
}

fn collect_fixtures(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(root, &mut out);
    out.sort();
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("cktest") {
            out.push(path);
        }
    }
}

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is `<repo>/src/rust/crates/ck_driver`. Strip four
    // segments to reach the repo root where `tests/` lives.
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("repo root").to_path_buf();
    }
    p
}
