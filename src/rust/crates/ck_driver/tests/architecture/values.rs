//! V1 — the value-type domain-gate rules (`plan_values_02.md` §1.6), error-level
//! like every rule in this harness:
//!
//!   V1: no per-type domain gate. `bit` (like every scalar) TRUNCATES —
//!       `let i: bit = 5` is `5 & 1`, no check (§1.6) — so the deleted
//!       `check_bit_literal_domain` / `E0740` per-type gate must never
//!       reappear in any crate's production source. A gap is closed with the
//!       generic coercion law, never a type-named range check; this test makes
//!       the regrowth of the gate a red build, not a review note.

use std::fs;
use std::path::PathBuf;

use super::workspace_root;

/// The tokens that spell the deleted per-type domain gate. `check_bit_literal_domain`
/// was the checker method; `E0740` / `e0740` was its diagnostic. None has any
/// legitimate use in production code — their presence *is* the gate returning.
const BANNED_DOMAIN_GATE: &[&str] = &["check_bit_literal_domain", "E0740", "e0740"];

/// Every production `.rs` file under `crates/*/src` (test trees excluded — a
/// test fixture may still describe the gate's absence), returned as
/// `(path, source)`.
fn all_production_sources() -> Vec<(PathBuf, String)> {
    let crates_dir = workspace_root().join("crates");
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = fs::read_dir(&crates_dir)
        .expect("read crates/ dir")
        .flatten()
        .map(|e| e.path().join("src"))
        .filter(|p| p.is_dir())
        .collect();
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read crate src").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let src = fs::read_to_string(&path).expect("read source");
                out.push((path, src));
            }
        }
    }
    out.sort();
    assert!(
        !out.is_empty(),
        "no production sources found under crates/*/src"
    );
    out
}

#[test]
fn v1_no_bit_domain_gate() {
    let mut violations = Vec::new();
    for (path, src) in all_production_sources() {
        for (i, line) in src.lines().enumerate() {
            // The rule bans CODE, not prose: a comment may cite the deleted
            // gate to explain its absence (this file does). Skip comment lines.
            if line.trim_start().starts_with("//") {
                continue;
            }
            for needle in BANNED_DOMAIN_GATE {
                if line.contains(needle) {
                    violations.push(format!(
                        "{}:{}: `{needle}` in production code — the per-type `bit` \
                         domain gate is deleted; `bit` truncates like every scalar \
                         (plan_values_02.md §1.6), it gets no gate `ireduce` does not \
                         already impose",
                        path.display(),
                        i + 1
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule V1 violated (the `bit` per-type domain gate \
         reappeared — plan_values_02.md §1.6):\n  - {}",
        violations.join("\n  - ")
    );
}
