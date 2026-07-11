//! P1–P3 — the slice-2 (`slice_primitives.md`) architecture rules, error-level
//! like every rule in this harness:
//!
//!   P1: the scalar-leaf set is CLOSED and COMPLETE — every leaf `newtype`
//!       (a `{ size, signed, float }` attribute block) in the corpus lives in
//!       a Floor unit, carries all three machine attributes, and the live
//!       floor declares exactly the sanctioned scalars — the type-level
//!       sibling of F2's closed `intrinsic.<op>` registry.
//!   P2: no by-name scalar lowering — `ck_types` / `ck_lower` / `ck_codegen`
//!       production code contains no scalar-name string (`"i8"`, `"u64"`,
//!       `"Bool"`, …): every scalar→Cranelift decision reads the settled
//!       `LeafReprs` by `TypeId` through the one generic `(float, size)` law
//!       (`ClifRepr::of_leaf`). The well-known spellings live in exactly one
//!       place — `ck_hir::leaf` (the registry's home) — and nowhere else.
//!   P3: the `Ty::Primitive` variant stays dead — its deletion makes a Rust
//!       reintroduction fail to compile everywhere it was matched, and this
//!       rule additionally greps the checker so a *new* variant of the same
//!       name (or a new scalar tag enum) cannot land quietly.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use super::workspace_root;

/// The sanctioned scalar leaves — `plan_values_02.md` §4a / `slice_primitives.md`
/// (owner decisions 2026-07-10). The canonical enumeration is `Floor.ckh`
/// itself; this list pins it closed: a NEW leaf fails P1 until it is
/// deliberately added here and in the floor in one change.
const SANCTIONED_LEAVES: &[&str] = &[
    "i8", "i16", "i32", "i64", // signed ints
    "u8", "u16", "u32", "u64", // unsigned ints
    "f8", "f16", "f32", "f64", // floats (f8/f16 ride the f32 repr)
    "Bool", "bit", "byte", "Char", // the distinct-identity words
];

/// A leaf declaration parsed off one source line: `newtype <name> { size: N,
/// signed: B, float: B }`. Returns `(name, has_size, has_signed, has_float)`
/// for any `newtype … { … }` line; `None` for a non-leaf line.
fn parse_leaf_line(line: &str) -> Option<(String, bool, bool, bool)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("newtype ")?;
    let brace = rest.find('{')?;
    // `newtype N = R` / `newtype N composes …` are not leaves; a leaf's block
    // opens before any `=` on the line.
    if rest[..brace].contains('=') {
        return None;
    }
    let name = rest[..brace].trim().to_owned();
    let block = &rest[brace..];
    Some((
        name,
        block.contains("size:"),
        block.contains("signed:"),
        block.contains("float:"),
    ))
}

#[test]
fn p1_leaf_set_is_closed_complete_and_floor_confined() {
    let sanctioned: BTreeSet<&str> = SANCTIONED_LEAVES.iter().copied().collect();
    let mut violations = Vec::new();
    let mut live_floor_leaves: BTreeSet<String> = BTreeSet::new();

    for path in super::floor::collect_corpus_ck_files() {
        let is_floor = path.file_stem().is_some_and(|s| s == "Floor");
        let src = fs::read_to_string(&path).expect("read corpus file");
        for (i, line) in src.lines().enumerate() {
            let Some((name, size, signed, float)) = parse_leaf_line(line) else {
                continue;
            };
            let at = format!("{}:{}", path.display(), i + 1);
            // A leaf's only content is a machine fact — that is the floor's
            // domain (owner decision, slice_primitives): leaves live in the
            // Floor unit and nowhere else.
            if !is_floor {
                violations.push(format!(
                    "{at}: leaf `newtype {name}` outside the Floor unit"
                ));
                continue;
            }
            if !(size && signed && float) {
                violations.push(format!(
                    "{at}: leaf `newtype {name}` has an incomplete machine-attribute \
                     block (needs all of size / signed / float)"
                ));
            }
            if !sanctioned.contains(name.as_str()) {
                violations.push(format!(
                    "{at}: `newtype {name}` is not a sanctioned scalar leaf — the set \
                     is closed (plan_values_02 §4a); a new leaf is an owner decision"
                ));
            }
            live_floor_leaves.insert(name);
        }
    }

    // The live floor declares the WHOLE set — a missing leaf is as much a
    // drift as an extra one.
    for leaf in &sanctioned {
        if !live_floor_leaves.contains(*leaf) {
            violations.push(format!(
                "the live Floor unit (tests/corpus/stdlib) does not declare the \
                 sanctioned leaf `{leaf}`"
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "architectural-rule P1 violated (the scalar-leaf set is closed, \
         complete, and Floor-confined — slice_primitives.md):\n  - {}",
        violations.join("\n  - ")
    );
}

/// Every production `.rs` file of one crate's `src/`, with any trailing
/// `#[cfg(test)]` module stripped (the harness bans production spellings; a
/// test fixture may name a leaf to register it).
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

#[test]
fn p2_no_by_name_scalar_branch_in_types_lower_codegen() {
    // Every scalar spelling, quoted — the shape of a by-name arm or probe
    // (`match name { "i8" => … }`, `== "Bool"`). The one sanctioned home for
    // these spellings is `ck_hir::leaf` (the well-known registry); the
    // checker, the pass, and the backend read reprs by `TypeId` only.
    let banned: Vec<String> = SANCTIONED_LEAVES
        .iter()
        .map(|l| format!("\"{l}\""))
        .collect();
    let mut violations = Vec::new();
    for krate in ["ck_types", "ck_lower", "ck_codegen"] {
        for (path, src) in production_sources(krate) {
            for (i, line) in src.lines().enumerate() {
                // A comment may cite a spelling (e.g. "never a `match \"u8\"`
                // arm"); the rule bans CODE, so comment lines are skipped.
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for needle in &banned {
                    if line.contains(needle.as_str()) {
                        violations.push(format!(
                            "{}:{}: scalar spelling {needle} in production code — a \
                             scalar decision reads the LeafRepr by TypeId, never a name",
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
        "architectural-rule P2 violated (no by-name scalar lowering — \
         slice_primitives.md arch-test 2):\n  - {}",
        violations.join("\n  - ")
    );
}

#[test]
fn p3_ty_primitive_stays_dead() {
    // The variant is DELETED, so any Rust reintroduction of a `Ty::Primitive`
    // match arm fails to compile — that is the primary gate. This grep is the
    // belt to that suspender: the checker's type IR must not regrow a scalar
    // tag under the old name (`Primitive` as an enum or variant), and no
    // crate may spell `Ty::Primitive` again.
    let mut violations = Vec::new();
    for krate in ["ck_types", "ck_lower", "ck_codegen", "ck_hir", "ck_driver"] {
        for (path, src) in production_sources(krate) {
            for (i, line) in src.lines().enumerate() {
                if line.contains("Ty::Primitive") || line.contains("enum Primitive") {
                    violations.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule P3 violated (`Ty::Primitive` / a scalar tag enum \
         returned — slice_primitives.md arch-test 3):\n  - {}",
        violations.join("\n  - ")
    );
}
