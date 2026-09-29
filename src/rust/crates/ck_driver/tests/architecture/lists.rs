//! L1 — **a list is recognized, and its descriptor words are read, only in
//! the list tier** (`crates/ck_lower/src/lower/list_*.rs`), error-level like
//! every rule here.
//!
//! `redesign_lists.md` V1 found "a list" implemented several times over: three
//! paths lowered an index read, `len` lived in three places, and the codegen
//! list tier addressed a mock header of its own. Every one of them knew where
//! a list's two words sit — the buffer's address and its length, the
//! `(| position, len |)` row `Types.ck` declares — and each knew it its own
//! way. So the rule is the confinement of that knowledge: the declaration's
//! row is reached through `descriptor_row(`, and only the list tier may call
//! it. An element load, an element store and a length read all start from
//! those two words, so a file that cannot name them cannot emit any of the
//! three; it asks the list tier (`element_address`, `descriptor_len`,
//! `store_list_element`) instead, and there is one path.
//!
//! The same holds one step earlier, for knowing a type IS a list: the pass
//! reads the well-known `List` id through `builder.list_id()`, and only the
//! tier may (every other file asks `is_list_ty`). A second recognizer is how a
//! second list tier starts.
//!
//! No allow-list: nothing outside the tier has a reason to know either.
//!
//! Red-proof: call `self.descriptor_row(span)` or `self.builder.list_id()`
//! from `ck_lower/src/lower/place.rs` and this fails naming the line.

use super::values::all_production_sources;

/// The two doors: a list descriptor's layout, and the well-known `List` id.
const L1_DOORS: &[&str] = &["descriptor_row(", "builder.list_id()"];

/// The list tier's files, matched as a path fragment so the check is
/// checkout-location independent.
const L1_HOME: &str = "ck_lower/src/lower/list_";

#[test]
fn l1_a_list_descriptor_is_read_only_in_the_list_tier() {
    let mut violations = Vec::new();
    for (path, src) in all_production_sources() {
        if path.to_string_lossy().contains(L1_HOME) {
            continue;
        }
        for (i, line) in src.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if L1_DOORS.iter().any(|door| code.contains(door)) {
                violations.push(format!("  - {}:{}", path.display(), i + 1));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule L1 violated (a list's descriptor row or its id is read \
         outside `{L1_HOME}*.rs`; ask the list tier — `is_list_ty`, the element \
         address, the length, the store — instead):\n{}",
        violations.join("\n")
    );
}
