//! R7 — the traits-tier architecture rule (traits T-2, debt #4), error-level
//! like every rule in this harness. Split to a sibling module (the floor.rs
//! precedent) to hold `main.rs` under its own R3 cap.
//!
//!   R7: no Rust name-keyed **primitive-trait table** survives. Primitive
//!       trait-satisfaction flows only through registered coherence rows.

use std::fs;

use super::{EXPECTED_GRAPH, collect_rs_files, workspace_root};

/// The Rust name-keyed **primitive-trait table** traits T-2 deleted (debt #4) —
/// banned from ever reappearing in any crate's `src/`. `PRIMITIVE_TRAITS` was a
/// `&[&str]` of trait names (`"Equals"`, `"Hash"`) that
/// `ProjectCoherenceTable::decide` consulted to grant a scalar leaf trait
/// satisfaction "by language definition", by-NAME, bypassing the coherence
/// table. That is exactly the floor-drift antipattern the one-law stance forbids
/// (`plan_traits §0`, `CLAUDE.md`): a primitive is not bespoke — its
/// `Equals`/`Ord`/… come from `Prelude.ck`'s real `impl Equals<i8>` (…) coherence
/// rows, probed like any nominal. The symbol is gone for good, never re-homed to
/// another crate. (This module names it in the const below; R7 scans only `src/`,
/// so its own `tests/` text is exempt.)
const R7_DELETED_PRIMITIVE_TRAIT_TABLE_SYMBOLS: &[&str] = &["PRIMITIVE_TRAITS"];

/// R7 (traits): no Rust name-keyed primitive-trait table survives. Scans every
/// crate's `src/` for the banned symbol; any reappearance — a re-declaration, a
/// re-homed const in another crate — fails. After traits T-2, primitive
/// trait-satisfaction flows ONLY through registered coherence rows (the `decide`
/// nominal probe), never a by-name membership test. Red-proof: reintroducing
/// `const PRIMITIVE_TRAITS: &[&str] = &["Equals", "Hash"];` (or any use of the
/// name) in a `src/` file makes this fail; removing it restores green.
#[test]
fn r7_deleted_primitive_trait_table_stays_dead() {
    let root = workspace_root();
    let mut src_files = Vec::new();
    for (crate_name, _) in EXPECTED_GRAPH {
        collect_rs_files(
            &root.join("crates").join(crate_name).join("src"),
            &mut src_files,
        );
    }
    let mut violations = Vec::new();
    for path in &src_files {
        let text =
            fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        for banned in R7_DELETED_PRIMITIVE_TRAIT_TABLE_SYMBOLS {
            if text.contains(banned) {
                let rel = path.strip_prefix(&root).unwrap_or(path);
                violations.push(format!(
                    "  - {}: banned name-keyed primitive-trait symbol `{banned}`",
                    rel.display()
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R7 violated (deleted name-keyed primitive-trait table reappeared):\n{}",
        violations.join("\n")
    );
}
