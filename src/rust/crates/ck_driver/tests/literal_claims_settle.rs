//! The **`LiteralClaims` settle-pass tier** (`plan_literals` slice 8c): the
//! driver settles the live stdlib's eight `impl Literal<T>` claims — extracting
//! their markers, patterns, and `from_literal` `FnId`s, and synthesizing each
//! claim's captures record by running `LiteralDSL::capture_shape` over its
//! pattern through the bounded evaluator (the first production consumption of the
//! CkLang matcher). This asserts the settled table is complete and inspectable,
//! and that the marker-uniqueness / presence checks stay quiet on the clean
//! roster. All error-level.

use std::collections::BTreeSet;
use std::path::PathBuf;

use ck_driver::compile::literal_claims::{LiteralClaim, settle_stdlib_claims};

/// The live freestanding stdlib root (`tests/corpus/stdlib`).
fn stdlib_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable")
        .join("tests")
        .join("corpus")
        .join("stdlib")
}

/// The claim with the given written type key (`Color`, `Money<USD>`, …).
fn claim<'a>(claims: &'a [LiteralClaim], key: &str) -> &'a LiteralClaim {
    claims
        .iter()
        .find(|c| c.type_key == key)
        .unwrap_or_else(|| panic!("no settled claim for `{key}`"))
}

/// The marker texts of a claim, as a set (order-independent).
fn markers(c: &LiteralClaim) -> BTreeSet<&str> {
    c.markers.iter().map(|m| m.text.as_str()).collect()
}

/// The whole roster settles: eight claims, each with a marker, a fold `FnId`,
/// and a synthesized captures record — and NO settle-pass diagnostics (the live
/// roster has unique, present markers).
#[test]
fn live_stdlib_settles_eight_clean_claims() {
    let (table, diags) = settle_stdlib_claims(&stdlib_root());
    assert!(
        diags.is_empty(),
        "the live roster settles clean, got: {:?}",
        diags.iter().map(|d| &d.code).collect::<Vec<_>>()
    );
    let claims = table.claims();
    assert_eq!(claims.len(), 8, "eight `impl Literal<T>` claims");
    for c in claims {
        assert!(!c.markers.is_empty(), "`{}` declares a marker", c.type_key);
        assert!(
            !c.fold_fns.is_empty(),
            "`{}` has a from_literal FnId",
            c.type_key
        );
        assert!(
            c.captures.is_some(),
            "`{}` synthesized a captures record via capture_shape",
            c.type_key
        );
    }
}

/// The extracted marker sets match the authored claims — including a same-type
/// dual marker (`$` and `USD` → `Money<USD>`, legal) and the multi-byte `°`.
#[test]
fn extracted_marker_sets_match_the_claims() {
    let (table, _) = settle_stdlib_claims(&stdlib_root());
    let claims = table.claims();
    assert_eq!(markers(claim(claims, "Color")), ["#"].into_iter().collect());
    assert_eq!(
        markers(claim(claims, "Money<USD>")),
        ["$", "USD"].into_iter().collect(),
        "dual markers for one currency"
    );
    assert_eq!(
        markers(claim(claims, "Money<EUR>")),
        ["€", "EUR"].into_iter().collect()
    );
    assert_eq!(markers(claim(claims, "Geo")), ["°"].into_iter().collect());
}
