//! `.cktest` conformance harness.
//!
//! Scans every `.cktest` file under the repo's top-level `tests/`, parses
//! it, runs the v0 compiler pipeline over its `# page:` blocks, and asserts
//! the result matches the fixture's `# expected:` sections byte-for-byte.
//!
//! Which sections a fixture carries is decided by its `tests/<topic>/`
//! directory, via [`topic_sections`]: a `lex` fixture blesses `tokens` +
//! `diagnostics`, a `parser` fixture blesses `cst` + `diagnostics`, and every
//! other topic (`resolve`, `types`, …) blesses `diagnostics` only — a token or
//! CST dump is not the subject there. A section outside the topic's set is
//! rejected as an error; re-bless to strip it.
//!
//! Bless mode (`CK_BLESS=1 cargo test`) rewrites every fixture with the
//! freshly-rendered output instead of asserting. Workflow:
//!
//!   1. Write `tests/<topic>/<name>.cktest` with `# page:` blocks only.
//!   2. `CK_BLESS=1 cargo test --test conformance` — fixture gains its
//!      topic's `# expected:` sections.
//!   3. Eyeball the generated sections; if correct, commit both source +
//!      expected. Drift later fails the test loudly.
//!
//! Per `docs/compiler-level-testing.md` the eventual replacement is
//! structural `Testing::trap` calls inside `# tests` blocks. That requires
//! the parser, name resolver, and effect resolver to land first — until
//! then, snapshot-style `# expected:` is the v0 surface.

use std::fs;
use std::path::{Path, PathBuf};

use ck_cktest::{
    CkTest, ExpectedKind, parse, reconcile_diagnostic_traps, render, render_blessed, topic_sections,
};

/// Ratchet: the total number of diagnostics across the whole `tests/` suite
/// that are **not** claimed by a `# trap` block. A fixture with no `# trap`
/// contributes all of its diagnostics; a fully-trapped fixture contributes
/// zero. The cap only ratchets **down** — every change that adds `# trap`
/// coverage to a topic lowers it, and when it reaches 0 every diagnostic the
/// suite emits is authored intent. Do **not** raise it to land new untrapped
/// diagnostics: add `# trap` lines (or fix the fixture) instead.
///
/// Baseline 113 (2026-05-29): the whole suite except `tests/parser/record/`,
/// which is the pilot — fully `# trap`-covered, contributing 0. Bring other
/// topics up to the same bar and lower this each time.
///
/// 112 (2026-05-30, TY5): `tests/parser/fn/with_effect_clause.cktest` gained a
/// `# trap` block (its `line.bytes()` now lowers to a method call and fires
/// **E0728** — no `String::bytes` in v0; trapping it forced trapping its
/// pre-existing **E0301** too, removing one untrapped diagnostic).
///
/// 102 (2026-07-17, alloc slice): the list-pattern exhaustiveness feature made
/// `tests/lex/program_match.cktest` fire a true **E0719** (non-exhaustive list
/// match) and `tests/parser/pattern/list_with_rest.cktest` a true **E0731**
/// (refutable `[…, ..rest]` `let`). Rather than let those two authored-intent
/// diagnostics ride as untrapped (they would have pushed the total to 114),
/// both fixtures were brought fully under `# trap` coverage — `program_match`'s
/// 11 diagnostics and `list_with_rest`'s 1 — so each now contributes 0 and the
/// cap tightens by 10.
///
/// 98 (2026-07-18, traits T-1b — the impl-body pipeline): impl method bodies now
/// resolve + typecheck (debt #34), so the five `tests/parser/impl/` fixtures
/// whose impl bodies reference undefined names (`x` / `None`) fire true **E0301**
/// cascades (`iter_multi_param` — a well-formed impl — legitimately so). Rather
/// than let those ride untrapped (they would have pushed the total to 108), all
/// five were brought fully under `# trap` coverage — their pre-existing parser
/// errors (E0042/E0043/E0045/E0046) included — so each contributes 0 and the cap
/// tightens by 4 (the four malformed fixtures' formerly-untrapped parser errors).
///
/// 94 (2026-07-19, Operators B2 — the content-driven operator law): a stdlib-less
/// `a + b` / `x * x` / `"…" ++ …` is now a type-driven `MethodCall` that, with no
/// stdlib impl in scope, fires a true **E0728** (no method `add`/`concat`/… on the
/// operand). Twenty fixtures across `tests/lex,parser,resolve,types` gained one
/// (2 each in `parenthesised_chain_parses` / `body_resolution`) — 22 E0728 total.
/// Rather than let those authored-intent diagnostics ride untrapped (they pushed
/// the total to 120), every affected fixture was brought fully under `# trap`
/// coverage — `program_basic`'s pre-existing E0055/E0301/E0036 and
/// `program_record`'s E0055 included — so each contributes 0. The cap tightens by
/// 4 below the 22-E0728 estimate (98): those two lex fixtures' four pre-existing
/// parser errors left the untrapped budget with them (the strict-exhaustive `#
/// trap` rule admits no partial block).
///
/// 93 (was 94): the `Show::show`/coercion slice added
/// `tests/types/coercion_scalar_to_string.cktest` under full `# trap` coverage (it
/// contributes 0), so the actual untrapped total sits one below the prior cap —
/// tightened here to match (ratchets only ever tighten).
///
/// 86 (was 87, 2026-09-29, arguments pin type parameters, R11): the renamed
/// `tests/types/args_pin_type_parameters.cktest` drew two E0706s when only the
/// turbofish pinned; `id(0)` now pins and checks clean, and `pair(1, "hi")`
/// pins `T = Int` from its first argument and draws one E0702 at the second.
///
/// 85 (was 86, 2026-09-29, the generics review): that E0702 is the fixture's
/// point, so it is trapped (`E0702: 13, 19`) and contributes 0.
const MAX_UNTRAPPED_DIAGNOSTICS: usize = 85;

/// Enforces the [`MAX_UNTRAPPED_DIAGNOSTICS`] ratchet. Fails if the suite has
/// *more* untrapped diagnostics than the cap (regression) **or fewer** (the cap
/// went stale and must be tightened — ratchets only ratchet).
#[test]
fn untrapped_diagnostics_do_not_exceed_ratchet() {
    let tests_root = repo_root().join("tests");
    let mut total = 0usize;
    let mut breakdown = Vec::new();
    for path in collect_fixtures(&tests_root) {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(test) = parse(&raw) else { continue };
        if test.pages.is_empty() {
            continue;
        }
        let actual = render(&test);
        let recon = reconcile_diagnostic_traps(&test.traps, &actual.actual_traps);
        if !recon.untrapped.is_empty() {
            total += recon.untrapped.len();
            breakdown.push(format!(
                "  {}: {} untrapped",
                rel(&path, &tests_root),
                recon.untrapped.len()
            ));
        }
    }
    breakdown.sort();
    assert!(
        total <= MAX_UNTRAPPED_DIAGNOSTICS,
        "untrapped-diagnostic ratchet exceeded: {total} > cap {MAX_UNTRAPPED_DIAGNOSTICS}.\n\
         Cover these with `# trap` lines (`E####: line, col`), do not raise the cap:\n{}",
        breakdown.join("\n"),
    );
    assert!(
        total == MAX_UNTRAPPED_DIAGNOSTICS,
        "untrapped-diagnostic ratchet is loose: actual {total} < cap \
         {MAX_UNTRAPPED_DIAGNOSTICS}. Lower MAX_UNTRAPPED_DIAGNOSTICS to {total} \
         (ratchets only tighten).",
    );
}

#[test]
fn cktest_fixtures_match_goldens() {
    let bless = std::env::var_os("CK_BLESS").is_some();
    // Suite mode: `CK_CKTEST_FILTER=record` (or `record/missing_brace`) keeps
    // only the fixtures whose path under `tests/` contains the filter, and
    // prints each match's diagnostics. Set by `scripts/test.sh --NAME[:FILE]`.
    let filter = std::env::var("CK_CKTEST_FILTER")
        .ok()
        .filter(|s| !s.is_empty());
    let tests_root = repo_root().join("tests");

    let mut fixtures = collect_fixtures(&tests_root);
    assert!(
        !fixtures.is_empty(),
        "no .cktest fixtures under {tests_root:?}; add one in tests/lex/, tests/parser/, etc."
    );

    if let Some(needle) = &filter {
        fixtures.retain(|p| rel(p, &tests_root).contains(needle.as_str()));
        assert!(
            !fixtures.is_empty(),
            "no .cktest fixtures match filter {needle:?} under {tests_root:?}"
        );
    }

    let mut failures = Vec::new();
    for path in &fixtures {
        if filter.is_some() && !bless {
            print_diagnostics(path, &tests_root);
        }
        if let Err(msg) = check_one(path, &tests_root, bless) {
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

fn check_one(path: &Path, tests_root: &Path, bless: bool) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read failed: {e}"))?;
    let test = parse(&raw).map_err(|e| format!("parse: {e}"))?;

    if test.pages.is_empty() {
        return Err("fixture has no `# page:` blocks".into());
    }

    // The `tests/<topic>/` directory selects which `# expected:` sections this
    // fixture blesses and is checked against: lex → tokens, parser → cst, and
    // diagnostics everywhere. A type-system fixture carries no token/CST dump.
    let topic = topic_of(path, tests_root);
    let required = topic_sections(&topic);

    if bless {
        let blessed = render_blessed(&test, &topic);
        if blessed != raw {
            fs::write(path, &blessed).map_err(|e| format!("write failed: {e}"))?;
        }
        return Ok(());
    }

    let actual = render(&test);
    let mut issues = topic_section_issues(&test, &topic, required);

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

    // A `# trap` block (hand-authored, never blessed) is reconciled
    // strict-exhaustively against the actual diagnostics: every declared trap
    // must fire and no diagnostic may go untrapped. It coexists with the
    // `# expected: diagnostics` snapshot until the diagnostic-trap migration
    // (T2) retires the latter.
    if !test.traps.is_empty() {
        let recon = reconcile_diagnostic_traps(&test.traps, &actual.actual_traps);
        if !recon.is_clean() {
            let mut lines = vec!["`# trap` reconciliation failed:".to_string()];
            lines.extend(
                recon
                    .unfired
                    .iter()
                    .map(|t| format!("  declared trap never fired: {t}")),
            );
            lines.extend(
                recon
                    .untrapped
                    .iter()
                    .map(|t| format!("  diagnostic emitted but not trapped: {t}")),
            );
            issues.push(lines.join("\n"));
        }
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join("\n"))
    }
}

/// Validate a fixture's `# expected:` sections against its topic's set: every
/// `required` section must be present, and no section outside the set may
/// appear. Returns one issue string per violation (empty when the shape is
/// clean). A stray section is an error, not tolerated bloat — re-bless strips it.
fn topic_section_issues(test: &CkTest, topic: &str, required: &[ExpectedKind]) -> Vec<String> {
    let mut issues = Vec::new();
    for &kind in required {
        if !test.expected.iter().any(|s| s.kind == kind) {
            issues.push(format!("missing required `# expected: {kind}` section"));
        }
    }
    for section in &test.expected {
        if !required.contains(&section.kind) {
            issues.push(format!(
                "unexpected `# expected: {kind}` section for topic `{topic}` \
                 (run with CK_BLESS=1 to strip it). This topic blesses only: {allowed}",
                kind = section.kind,
                allowed = required
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
        }
    }
    issues
}

/// The `tests/<topic>/` directory a fixture lives under (`lex`, `parser`,
/// `resolve`, `types`, …) — the first path component below `tests/`. Drives
/// which `# expected:` sections the fixture blesses. A fixture sitting directly
/// in `tests/` (no topic dir) yields its file stem, which falls through to the
/// diagnostics-only default in [`topic_sections`].
fn topic_of(path: &Path, root: &Path) -> String {
    rel(path, root)
        .split('/')
        .next()
        .unwrap_or_default()
        .to_string()
}

/// `tests/`-relative path with `/` separators, for filtering and display.
fn rel(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Print one fixture's actual diagnostics (suite mode). Lets `--NAME`
/// surface exactly what parse errors a topic emits without manually opening
/// each fixture. Read/parse failures print rather than panic so one broken
/// fixture doesn't mask the rest; the assertion loop still reports them.
fn print_diagnostics(path: &Path, root: &Path) {
    println!("\n=== {} ===", rel(path, root));
    let body = match fs::read_to_string(path) {
        Ok(raw) => match parse(&raw) {
            Ok(test) => render(&test).get(ExpectedKind::Diagnostics).to_string(),
            Err(e) => format!("<parse error: {e}>\n"),
        },
        Err(e) => format!("<read error: {e}>\n"),
    };
    print!("{body}");
}

/// Topics under `tests/` this harness does **not** own.
///
/// `capability/` fixtures declare a BACK-HALF outcome in a `# capability` block
/// (does it lower / does it assemble / what does it exit with) and are
/// reconciled by `capability.rs` against the real compile → link → run path with
/// the stdlib closure injected. This harness renders a fixture through the
/// SINGLE-PAGE, stdlib-less front end: for a capability cell that snapshots the
/// absence of the stdlib — noise that says nothing about the cell — and would
/// drag that noise into the untrapped-diagnostic ratchet. Skipping the topic
/// keeps the two harnesses' contracts disjoint; no existing fixture is affected.
const FOREIGN_TOPICS: &[&str] = &["capability"];

fn collect_fixtures(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(root, &mut out);
    out.retain(|p| !FOREIGN_TOPICS.contains(&topic_of(p, root).as_str()));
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
