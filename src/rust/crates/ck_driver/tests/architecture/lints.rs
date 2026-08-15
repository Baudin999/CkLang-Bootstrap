//! R12 — **every lint suppression carries its written justification**,
//! error-level like every rule in this harness (CLAUDE.md §3; global rule:
//! "every allow-list entry carries a written justification" — an `#[allow]`
//! IS an allow-list of size one, and an unjustified one is invisible debt).
//!
//! A suppression site is any `#[allow(…)]` / `#![allow(…)]` / `#[expect(…)]` /
//! `#![expect(…)]` attribute in a workspace crate's `src/` or `tests/` tree
//! (the same file set R3/R4 scan). Each must carry its justification in one of
//! the four sanctioned house forms, all live in the tree today:
//!
//!   1. a `reason = "…"` field inside the attribute itself
//!      (`ck_driver/tests/common/mod.rs`, `ck_lower/src/lower/entry.rs`);
//!   2. a trailing `//` comment after the attribute on the same line
//!      (`ck_driver/src/compile/fn_main.rs` and most `too_many_arguments`
//!      sites);
//!   3. a plain `//` comment on the line directly above the attribute — this
//!      is also how the module-level "(global rule 4)" notes justify their
//!      `#![allow(…)]` (`ck_types/src/bounded_eval.rs`,
//!      `ck_driver/src/literal_lex.rs`). A doc comment (`///`, `//!`) does NOT
//!      count: it documents the item, not the suppression;
//!   4. a `// Reason:` comment on the line directly below the attribute's
//!      closing bracket, between the attribute and its item
//!      (`ck_types/src/driver.rs`, `ck_driver/src/lib.rs`). The `Reason:`
//!      prefix is REQUIRED in this position so an incidental comment about the
//!      first statement of a body can never masquerade as a justification.
//!
//! Both directions, the stale-allow-list pattern: an unjustified site fails
//! forward, and a sanctioned form no site in the tree uses any more fails
//! backward — a detection arm for a dead convention is a claim the contract
//! can no longer test, so the arm is deleted when the convention dies.
//!
//! Red-proof: strip the trailing comment off any justified
//! `#[allow(clippy::too_many_arguments)]` and this fails naming the site;
//! restore it and the rule is green again.

use std::fs;

/// The attribute heads that suppress a lint. Prefix-matched against the
/// trimmed line, so indentation and inner (`#!`) vs. outer (`#`) forms are
/// all caught.
const R12_SUPPRESSION_HEADS: &[&str] = &["#[allow(", "#![allow(", "#[expect(", "#![expect("];

/// The prefix a below-the-attribute justification comment must carry (form 4).
const R12_BELOW_PREFIX: &str = "// Reason:";

/// The four sanctioned justification forms, named for the staleness check.
const R12_FORMS: &[&str] = &[
    "reason-field",
    "trailing-comment",
    "comment-above",
    "reason-below",
];

/// A plain `//` line comment — NOT a doc comment (`///` documents the item and
/// `//!` the module; neither says anything about the suppression).
fn is_plain_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("//") && !t.starts_with("///") && !t.starts_with("//!")
}

/// The attribute's closing position — `(line index, byte offset just past the
/// closing `]`)` — found by counting brackets from the head line until the
/// `[…]` balances. A `]` inside a `reason` string would close this early, but
/// only after form 1 has already accepted the site, and any other mis-parse
/// fails loudly toward MORE justification, never silently toward less.
fn attribute_close(lines: &[&str], start: usize) -> (usize, usize) {
    let mut depth: i64 = 0;
    for (j, line) in lines.iter().enumerate().skip(start) {
        for (k, c) in line.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        return (j, k + 1);
                    }
                }
                _ => {}
            }
        }
    }
    (lines.len().saturating_sub(1), 0)
}

/// Which sanctioned form (if any) justifies the suppression attribute starting
/// at line `start` and closing at `(end, close_col)`.
fn justification_form(
    lines: &[&str],
    start: usize,
    end: usize,
    close_col: usize,
) -> Option<&'static str> {
    // Form 1: a `reason = "…"` field anywhere inside the attribute.
    if lines[start..=end].iter().any(|l| {
        let compact: String = l.chars().filter(|c| !c.is_whitespace()).collect();
        compact.contains("reason=")
    }) {
        return Some("reason-field");
    }
    // Form 2: a trailing `//` comment after the closing `]` on its line.
    if lines[end][close_col..].contains("//") {
        return Some("trailing-comment");
    }
    // Form 3: a plain `//` comment directly above the attribute.
    if start > 0 && is_plain_comment(lines[start - 1]) {
        return Some("comment-above");
    }
    // Form 4: a `// Reason:` comment directly below the closing bracket.
    if lines
        .get(end + 1)
        .is_some_and(|l| l.trim_start().starts_with(R12_BELOW_PREFIX))
    {
        return Some("reason-below");
    }
    None
}

#[test]
fn r12_every_lint_suppression_is_justified() {
    let root = super::workspace_root();
    let mut violations = Vec::new();
    let mut seen_forms: std::collections::BTreeSet<&'static str> =
        std::collections::BTreeSet::new();
    let mut site_count = 0usize;

    for path in super::collect_crate_source_files(&root) {
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        let lines: Vec<&str> = text.lines().collect();
        let rel = path.strip_prefix(&root).unwrap_or(&path).to_path_buf();
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            if !R12_SUPPRESSION_HEADS.iter().any(|h| trimmed.starts_with(h)) {
                continue;
            }
            site_count += 1;
            let (end, close_col) = attribute_close(&lines, i);
            match justification_form(&lines, i, end, close_col) {
                Some(form) => {
                    seen_forms.insert(form);
                }
                None => violations.push(format!("{}:{}: {trimmed}", rel.display(), i + 1)),
            }
        }
    }

    // Scanner hygiene: an empty scan means the head patterns (or the file
    // collection) drifted and the rule silently checks nothing.
    assert!(
        site_count > 0,
        "R12 scanned zero suppression attributes — the detector drifted; fix \
         R12_SUPPRESSION_HEADS or the file collection"
    );

    assert!(
        violations.is_empty(),
        "architectural-rule R12 violated (a lint suppression carries no written \
         justification — CLAUDE.md §3, every allow-list entry is justified):\n  - {}\n\n\
         Resolve by: (a) deleting the attribute if the lint no longer fires, \
         (b) fixing the code so it need not be suppressed, or (c) writing an \
         honest one-line justification in a sanctioned form — a `reason = \"…\"` \
         field, a trailing `//` comment, a plain `//` comment directly above, \
         or a `// Reason:` comment directly below the attribute. A doc comment \
         does not count: it documents the item, never the suppression.",
        violations.join("\n  - ")
    );

    // Stale-form hygiene (the V6/R4 stale-allow-list pattern, both directions):
    // every sanctioned form must still be exercised by at least one site, else
    // its detection arm tests a convention the codebase no longer has — delete
    // the arm (and this row) in the commit that retires the convention.
    let stale: Vec<&&str> = R12_FORMS
        .iter()
        .filter(|f| !seen_forms.contains(**f))
        .collect();
    assert!(
        stale.is_empty(),
        "architectural-rule R12 has stale justification-form arms (no site in \
         the tree uses them any more — delete the arm in the commit that \
         retired the convention): {stale:?}"
    );
}
