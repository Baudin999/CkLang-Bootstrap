//! S1 — **a `TypeSize` is only ever CONSTRUCTED inside
//! `crates/ck_types/src/arena_size/`**, error-level like every rule here.
//!
//! This is the machine-readable form of the lesson `ck_types::arena_size`'s
//! module header tells in prose, and prose is the half that failed: a
//! `LIST_HANDLE_BYTES = 8` constant outlived the repr it described, its doc
//! comment went on citing an enum variant no crate in the workspace ever had,
//! and every `List` was under-counted by one word — *everywhere it was sized* —
//! for as long as the constant existed. `record_abi`, which read the
//! declaration instead, gave the same field 16 bytes the whole time. Nobody saw
//! it, because nothing could see it: two answers to one question, and the wrong
//! one was the one written down.
//!
//! So the rule is the confinement, not the constant. `type_size` /
//! `frame_layout` / `Calc` are one walk over the declaration, they live in one
//! directory, and a `TypeSize` born anywhere else is by construction a *second*
//! answer — whatever it is named, and whether or not it happens to agree today.
//! (`ProjectSizeTable` is why this rule lands now: a size *table* is exactly
//! the shape the second answer takes next, so the memo and its guard land
//! together.)
//!
//! # What counts as construction
//!
//! Two forms, both of which put a byte number into a `TypeSize` from outside
//! the walk:
//!
//! 1. a `TypeSize { … }` **struct literal** — the fields are `pub`, so this is
//!    the open door;
//! 2. an **assignment into** `.bounded_bytes` / `.unbounded` on an existing
//!    value.
//!
//! `TypeSize::default()` and `TypeSize::unbounded_component(…)` are NOT
//! construction in this sense and are deliberately not caught: neither can
//! express a width. `default()` is the identity `combine` folds from, and
//! `unbounded_component` is the refusal — zero bounded bytes plus a named
//! reason. A caller reaching for either is saying "nothing" or "I cannot know",
//! which is the honest answer this whole module exists to protect.
//!
//! Both directions, the stale-allow-list pattern: a new construction site fails
//! forward, and an allow-list entry whose file no longer constructs anything
//! fails backward, so an exemption cannot outlive its reason.
//!
//! Red-proof: add `let _ = TypeSize { bounded_bytes: 8, unbounded: vec![] };`
//! to any production file outside the directory and this fails naming it.

use std::path::Path;

use super::values::all_production_sources;

/// The one directory a `TypeSize` may be born in — the size walk's own home,
/// matched as a path suffix so the check is checkout-location independent.
const S1_HOME: &str = "ck_types/src/arena_size";

/// The fields whose assignment is construction by another name.
const S1_FIELDS: &[&str] = &["bounded_bytes", "unbounded"];

/// Files outside [`S1_HOME`] that may still construct a [`ck_types::TypeSize`],
/// each with the one-line justification the global allow-list policy requires.
const S1_ALLOWED_FILES: &[(&str, &str)] = &[
    // The loop factor, not a width: `scaled` multiplies the ONE walk's answer
    // for an allocated type by the enclosing loop's bound. It writes no number
    // of its own — delete the multiply and the byte total comes from
    // `type_size` unchanged.
    (
        "ck_lower/src/arena.rs",
        "`scaled` multiplies the walk's own answer by a loop bound; it originates no width",
    ),
    // Test fixtures: these literals are the EXPECTED side of an assertion about
    // how a size is rendered (`size_value`, `measured_value`). They are compared
    // against the walk's answer, never fed to the compiler as one.
    (
        "ck_driver/src/compile/sizes/tests.rs",
        "expected-side fixtures for the size RENDERING helpers; asserted against, never fed in",
    ),
];

/// `text` with any trailing `a::b::` module qualification removed, so what
/// precedes a qualified name can be inspected (`x->ck_types::` ⇒ `x->`).
fn strip_path_qualification(text: &str) -> &str {
    let mut out = text;
    while let Some(head) = out.strip_suffix("::") {
        out = head.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
    }
    out
}

/// Whether `line`, whitespace-stripped, opens a `TypeSize` struct literal.
///
/// `TypeSize{` reached through `->` is a return **type**, not a literal —
/// including through a path (`->ck_types::TypeSize{`), so the module
/// qualification is walked back over before the arrow is looked for. A generic
/// position (`Vec<TypeSize>{`) never puts the brace against the name.
fn opens_a_type_size_literal(compact: &str) -> bool {
    let mut from = 0;
    while let Some(at) = compact[from..].find("TypeSize{") {
        let at = from + at;
        if !strip_path_qualification(&compact[..at]).ends_with("->") {
            return true;
        }
        from = at + "TypeSize{".len();
    }
    false
}

/// Whether `line`, whitespace-stripped, assigns into one of [`S1_FIELDS`].
///
/// A read (`x.bounded_bytes.saturating_add(…)`) and a comparison
/// (`a.bounded_bytes==b`) are not writes; a compound assignment
/// (`.bounded_bytes+=`) is.
fn assigns_a_size_field(compact: &str) -> bool {
    S1_FIELDS.iter().any(|field| {
        let needle = format!(".{field}");
        let mut from = 0;
        while let Some(at) = compact[from..].find(&needle) {
            let at = from + at;
            let rest = &compact[at + needle.len()..];
            let rest = rest.trim_start_matches(['+', '-', '*', '/', '|', '&', '^', '%']);
            if rest.starts_with('=') && !rest.starts_with("==") {
                return true;
            }
            from = at + needle.len();
        }
        false
    })
}

/// The allow-list row matching `path`, if any.
fn s1_exemption(path: &Path) -> Option<&'static str> {
    let display = path.to_string_lossy().into_owned();
    S1_ALLOWED_FILES
        .iter()
        .find(|(file, _)| display.ends_with(file))
        .map(|(file, _)| *file)
}

#[test]
fn s1_a_type_size_is_only_constructed_where_the_size_walk_lives() {
    let mut violations = Vec::new();
    let mut seen_allowed: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();

    for (path, src) in all_production_sources() {
        let display = path.to_string_lossy().into_owned();
        if display.contains(S1_HOME) {
            continue;
        }
        let exempt = s1_exemption(&path);
        for (i, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            if !opens_a_type_size_literal(&compact) && !assigns_a_size_field(&compact) {
                continue;
            }
            match exempt {
                Some(file) => {
                    seen_allowed.insert(file);
                }
                None => violations.push(format!(
                    "  - {}:{}: a `TypeSize` is constructed outside `{S1_HOME}`. \
                     A size that is not the ONE walk's answer is a second answer, \
                     and the second answer is the one that goes stale — that is \
                     the `LIST_HANDLE_BYTES` defect, which under-counted every \
                     `List` by a word for as long as it existed. Call \
                     `ck_types::type_size` / `frame_layout` (or price through \
                     `ProjectSizeTable`) instead.",
                    path.display(),
                    i + 1
                )),
            }
        }
    }

    // A stale exemption is invisible debt (CLAUDE.md): an allow-listed file that
    // no longer constructs anything must lose its row.
    let stale: Vec<&str> = S1_ALLOWED_FILES
        .iter()
        .map(|(file, _)| *file)
        .filter(|file| !seen_allowed.contains(file))
        .collect();
    assert!(
        stale.is_empty(),
        "architectural-rule S1 allow-list is stale (the exempt file constructs no \
         `TypeSize` any more — delete the row):\n  - {}",
        stale.join("\n  - ")
    );
    assert!(
        violations.is_empty(),
        "architectural-rule S1 violated (a `TypeSize` is born outside the size \
         walk's own directory):\n{}",
        violations.join("\n")
    );
}
