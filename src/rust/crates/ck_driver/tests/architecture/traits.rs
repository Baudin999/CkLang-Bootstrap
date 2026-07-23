//! R7 — the traits-tier architecture rule (traits T-2, debt #4), error-level
//! like every rule in this harness. Split to a sibling module (the floor.rs
//! precedent) to hold `main.rs` under its own R3 cap.
//!
//!   R7: no Rust name-keyed **primitive-trait table** survives. Primitive
//!       trait-satisfaction flows only through registered coherence rows.

//!   R8: the Prelude trait roster is COMPLETE against the floor — every type a
//!       floor leaf's `where`-list accepts has the corresponding trait impl
//!       (so widening a `where`-list automatically demands impls), and `Show`
//!       covers the ruled roster (every integer type + Bool + Char + byte +
//!       the world tier), with the LAW-deferred cells allow-listed with their
//!       citation (owner, 2026-07-23).

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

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

// ── R8 — trait-roster completeness against the floor (owner, 2026-07-23) ────

/// Each Prelude operator trait mapped to the floor leaf(s) whose `where`-list
/// enumerates the types that trait must cover with a (homogeneous-diagonal)
/// impl. The canonical enumeration is `Floor.ckh` itself — this table only
/// names WHICH leaf feeds WHICH trait, so a `where`-list widening (e.g. the
/// 2026-07-23 `ult`-family Bool/bit widening) automatically demands the impls.
const TRAIT_LEAVES: &[(&str, &[&str])] = &[
    ("Add", &["iadd", "fadd"]),
    ("Sub", &["isub", "fsub"]),
    ("Mul", &["imul", "fmul"]),
    ("Div", &["sdiv", "udiv", "fdiv"]),
    ("Rem", &["srem", "urem"]),
    ("Neg", &["ineg", "fneg"]),
    ("Equals", &["ieq", "feq"]),
    ("Ord", &["slt", "ult", "flt"]),
    ("BitAnd", &["band"]),
    ("BitOr", &["bor"]),
    ("BitXor", &["bxor"]),
    ("BitNot", &["bnot"]),
    ("Shl", &["ishl"]),
    ("Shr", &["sshr", "ushr"]),
];

/// The ruled `Show` roster (owner, 2026-07-23: "every base type defined, even
/// our own types like Money<Currency> needs a Show"): every integer type +
/// `Bool` + `Char` + `byte` + the Types.ck world tier. Floats and the
/// float-rendering world type are LAW-deferred — see [`SHOW_LAW_DEFERRED`].
const SHOW_REQUIRED: &[&str] = &[
    "i8",
    "i16",
    "i32",
    "i64",
    "u8",
    "u16",
    "u32",
    "u64",
    // `usize` is NOT a row: `type usize = u64` is a transparent alias (same
    // TypeId — the link.rs alias-registration fixpoint, desugar slice), so
    // `impl Show<u64>` covers it and a separate impl is an E0709 duplicate
    // (one was deleted for exactly that reason).
    "byte",
    "Bool",
    "Char",
    "Color",
    "Money<USD>",
    "Money<EUR>",
    "Date",
    "Time",
    "DateTime",
    "TimeSpan",
    "DateSpan",
];

/// The LAW-absent `Show` cells, each with its citation (allow-list rule: an
/// entry needs a written justification). Hygiene: an entry that GAINS an impl
/// must be moved to [`SHOW_REQUIRED`] in the same commit (the ratchet).
const SHOW_LAW_DEFERRED: &[(&str, &str)] = &[
    (
        "f8",
        "dtoa — float Show precision is a compile-time const, plan_traits §7",
    ),
    (
        "f16",
        "dtoa — float Show precision is a compile-time const, plan_traits §7",
    ),
    (
        "f32",
        "dtoa — float Show precision is a compile-time const, plan_traits §7",
    ),
    (
        "f64",
        "dtoa — float Show precision is a compile-time const, plan_traits §7",
    ),
    (
        "Geo",
        "dtoa — `lat°N lon°W` needs float→text; parked at its Types.ck impl site",
    ),
];

/// The repo root (two levels above `<repo>/src/rust`).
fn traits_repo_root() -> PathBuf {
    workspace_root()
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repo root above src/rust")
        .to_path_buf()
}

/// The live stdlib sources the impls live in, whitespace-stripped so an
/// `impl Add<i8,  i8,  i8>` probe is spelling-insensitive.
fn stdlib_impl_text() -> String {
    let stdlib = traits_repo_root()
        .join("tests")
        .join("corpus")
        .join("stdlib");
    let mut text = String::new();
    for unit in ["Prelude.ck", "Types.ck"] {
        let src = fs::read_to_string(stdlib.join(unit)).expect("read stdlib unit");
        // CODE only: a `//` comment narrating a pending impl (`impl Show<Geo> —
        // parked on dtoa`) must not read as the impl existing.
        for line in src.lines() {
            let code = line.split("//").next().unwrap_or("");
            text.push_str(code);
            text.push('\n');
        }
    }
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether the (whitespace-stripped) stdlib text carries an impl of `trait_name`
/// keyed on `ty` — the homogeneous diagonal `impl T<ty,` (binary) or `impl T<ty>`
/// (unary / single-slot).
fn has_impl(text: &str, trait_name: &str, ty: &str) -> bool {
    let stripped_ty: String = ty.chars().filter(|c| !c.is_whitespace()).collect();
    text.contains(&format!("impl{trait_name}<{stripped_ty},"))
        || text.contains(&format!("impl{trait_name}<{stripped_ty}>"))
}

/// The member types of leaf `name`'s `where`-list in the live `Floor.ckh`
/// (`fn name<T>(…) -> … where T is A or B or C`). Panics if the leaf is
/// missing — the table above would be stale.
fn where_list_members(floor_ckh: &str, name: &str) -> Vec<String> {
    let prefix = format!("fn {name}<");
    let line = floor_ckh
        .lines()
        .find(|l| l.trim_start().starts_with(&prefix))
        .unwrap_or_else(|| panic!("floor leaf `{name}` missing from Floor.ckh"));
    let (_, list) = line
        .split_once(" is ")
        .unwrap_or_else(|| panic!("floor leaf `{name}` has no `where … is` list"));
    // A two-variable leaf (`From … and To …`) would need the first clause only;
    // the leaves in TRAIT_LEAVES are all single-variable, so `and` never appears.
    list.split(" or ")
        .map(|t| t.trim().trim_end_matches('=').trim().to_owned())
        .collect()
}

/// R8a (floor-derived completeness): for every trait→leaf row, every type the
/// leaf's `where`-list accepts has the trait impl. Red-proof: removing
/// `impl Ord<Bool>` from Prelude.ck (or widening any `where`-list without its
/// impls) makes this fail; the impl restores green.
#[test]
fn r8_floor_where_lists_are_covered_by_prelude_impls() {
    let floor_ckh = fs::read_to_string(
        traits_repo_root()
            .join("tests")
            .join("corpus")
            .join("stdlib")
            .join("Floor.ckh"),
    )
    .expect("read stdlib Floor.ckh");
    let text = stdlib_impl_text();
    let mut violations = Vec::new();
    for (trait_name, leaves) in TRAIT_LEAVES {
        let mut types: BTreeSet<String> = BTreeSet::new();
        for leaf in *leaves {
            types.extend(where_list_members(&floor_ckh, leaf));
        }
        for ty in types {
            if !has_impl(&text, trait_name, &ty) {
                violations.push(format!(
                    "  - `{ty}` is in a {leaves:?} `where`-list but has no `impl {trait_name}<{ty}…>`"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R8a violated (a floor `where`-list accepts a type the \
         trait roster does not cover — widen the roster, not the gap):\n{}",
        violations.join("\n")
    );
}

/// R8b (`Show` completeness): every ruled roster member has `impl Show<T>`;
/// every LAW-deferred cell is still genuinely absent (stale-entry hygiene —
/// an impl landing moves its row to `SHOW_REQUIRED` in the same commit).
/// Red-proof: before the 2026-07-23 fill, `i8`/`i16`/`i32`/`byte`/`Bool`/
/// `Char` and the whole world tier had no impls — this test was RED on that
/// tree; the fill turned it green.
#[test]
fn r8_show_roster_is_complete_with_cited_deferrals() {
    let text = stdlib_impl_text();
    let mut violations = Vec::new();
    for ty in SHOW_REQUIRED {
        if !has_impl(&text, "Show", ty) {
            violations.push(format!("  - required `impl Show<{ty}>` is missing"));
        }
    }
    for (ty, cite) in SHOW_LAW_DEFERRED {
        if has_impl(&text, "Show", ty) {
            violations.push(format!(
                "  - `impl Show<{ty}>` landed but is still allow-listed ({cite}) — \
                 move it to SHOW_REQUIRED (the ratchet)"
            ));
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R8b violated (the ruled `Show` roster, owner 2026-07-23):\n{}",
        violations.join("\n")
    );
}
