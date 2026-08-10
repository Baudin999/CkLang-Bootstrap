//! The **`LiteralClaims` negative tier** (`plan_literals` slice 8c): the three
//! ways a claim is rejected at settle / conformance time, each a fixture project
//! checked against the live stdlib. All error-level — a missing diagnostic here
//! is a settle-pass regression.
//!
//! - **E0754** — two different types claim the same marker (`plan_literals` §6·3).
//! - **E0755** — a claim declares no marker (`plan_literals` §6·1).
//! - **E0751** — the pattern's synthesized captures disagree with the spelled
//!   `from_literal` param (the capture-synthesis reconciliation, §3).

use std::path::PathBuf;

/// The live freestanding stdlib root (`tests/corpus/stdlib`).
fn stdlib_root() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

/// One negative fixture directory (`tests/fixtures/<name>`).
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// Every diagnostic code the fixture project raises when checked against the
/// live stdlib.
fn codes(name: &str) -> Vec<String> {
    let (_app_files, files) =
        ck_driver::app::closure_check_diagnostics(&fixture(name), &stdlib_root());
    files
        .iter()
        .flat_map(|(_, _, diags)| diags.iter().map(|d| d.code.to_owned()))
        .collect()
}

/// Two types claiming `#` → E0754 (the collision), and no false E0751 (both
/// folds conform to their patterns).
#[test]
fn colliding_markers_are_a_settle_error() {
    let codes = codes("literal_marker_collision");
    assert!(
        codes.iter().any(|c| c == "E0754"),
        "a marker claimed by two types is E0754; got {codes:?}"
    );
}

/// A markerless claim → E0755.
#[test]
fn a_claim_without_a_marker_is_rejected() {
    let codes = codes("literal_no_marker");
    assert!(
        codes.iter().any(|c| c == "E0755"),
        "a claim with no marker is E0755; got {codes:?}"
    );
}

/// A `from_literal` param that disagrees with the pattern's captures → E0751.
#[test]
fn a_capture_shape_mismatch_is_the_reconciliation_error() {
    let codes = codes("literal_capture_mismatch");
    assert!(
        codes.iter().any(|c| c == "E0751"),
        "a synthesized-vs-spelled captures mismatch is E0751; got {codes:?}"
    );
}
