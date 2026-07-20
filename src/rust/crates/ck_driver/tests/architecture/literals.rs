//! The **front-end floor-drift lock** (`slice_prelude` arch-test 1,
//! `plan_literals` §0): the exotic-literal pipeline keeps its content in CkLang.
//! The lexer /
//! checker are a **generic, content-free** engine that matches patterns it is
//! *handed* from the settled `LiteralClaims` table; a world-type name or a
//! literal marker never appears as a Rust `sigil -> type` / `name -> type`
//! branch. This is the R8 content-free lock, one level up: R8 pins the const-eval
//! engine files, this pins the whole `ck_lex` + `ck_types` front end.
//!
//! Red-proof: inserting `resolve(name) == "Color"` or a `'#' => …` arm into any
//! `ck_lex` / `ck_types` production file makes this fail; removing it restores
//! green. The world-type names + markers all live in `Types.ck` / `LiteralDSL.ck`
//! as CkLang today, so this test is green on a clean tree.

use std::fs;
use std::path::PathBuf;

use super::workspace_root;

/// The world-type names and literal markers that must never appear as CODE in
/// the front-end crates — content flows from the settled claim table (source
/// bytes) at runtime, never a Rust `# -> Color` / `USD -> Money` map. Quoted /
/// char-literal form so a legitimate mention in a COMMENT (skipped below) or a
/// substring of an unrelated identifier never false-fires.
const BANNED_FRONTEND_LITERALS: &[&str] = &[
    // world-type names
    "\"Color\"",
    "\"Money\"",
    "\"Geo\"",
    "\"Date\"",
    "\"Time\"",
    "\"DateTime\"",
    "\"TimeSpan\"",
    "\"DateSpan\"",
    // literal marker content (the sigils / currency keywords a claim triggers on)
    "\"USD\"",
    "\"EUR\"",
    "\"°\"",
    "'#'",
    "\"#\"",
];

/// The front-end crates the lock pins: the lexer and the type checker. Neither
/// may grow a name-keyed literal->type branch — the sigil->type table stays
/// forbidden (`plan_literals` §0).
const FRONTEND_CRATES: &[&str] = &["ck_lex", "ck_types"];

/// Every production `.rs` file of one crate's `src/`, with any trailing
/// `#[cfg(test)]` module stripped (the harness bans production spellings; a
/// test fixture may name a world-type to build a scope). Mirrors the sibling
/// `primitives::production_sources`.
fn production_sources(krate: &str) -> Vec<(PathBuf, String)> {
    let root = workspace_root().join("crates").join(krate).join("src");
    assert!(root.is_dir(), "crate src missing: {}", root.display());
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read crate src").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.components().any(|c| c.as_os_str() == "tests")
            {
                let src = fs::read_to_string(&path).expect("read source");
                let prod = src
                    .split("#[cfg(test)]")
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                out.push((path, prod));
            }
        }
    }
    out.sort();
    assert!(!out.is_empty(), "no sources for crate {krate}");
    out
}

/// The front-end floor-drift lock: no world-type name or literal marker appears
/// as a name-keyed branch in `ck_lex` / `ck_types` production code. A comment may
/// cite one (e.g. "never a `# -> Color` map"); the rule bans CODE, so comment
/// lines are skipped.
#[test]
fn no_name_keyed_literal_type_branch_in_front_end() {
    let mut violations = Vec::new();
    for krate in FRONTEND_CRATES {
        for (path, src) in production_sources(krate) {
            for (i, line) in src.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for needle in BANNED_FRONTEND_LITERALS {
                    if line.contains(needle) {
                        violations.push(format!(
                            "{}:{}: front-end code names {needle} — a literal's type / \
                             marker is read from the settled claim table (source bytes), \
                             never a Rust `# -> Color` / `== \"Name\"` branch",
                            path.display(),
                            i + 1
                        ));
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural rule violated (front-end floor-drift lock — slice_prelude \
         arch-test 1, `plan_literals` §0):\n  - {}",
        violations.join("\n  - ")
    );
}
