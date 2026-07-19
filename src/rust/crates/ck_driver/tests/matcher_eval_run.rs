//! The **matcher integration tier** (`plan_literals` slice 8b-ii): the bounded
//! evaluator driven over the REAL, compiled `LiteralDSL::match_literal` /
//! `capture_shape` — the CkLang matcher run at compile time by the generic
//! evaluator, proving the "Rust grows the mechanism, CkLang grows the matcher"
//! split end to end.
//!
//! The provider is built by [`ck_driver::matcher_eval::build_matcher_harness`]
//! over the live freestanding stdlib (`tests/corpus/stdlib`, including the
//! matcher in `LiteralDSL.ck`); the three briefed world-type patterns
//! (Color / Money-US / Geo, the last with a multi-byte `°`) are matched against
//! real lexemes, captures read back out of the emulated region, and
//! `capture_shape` asserted for the same patterns. All error-level.

// This test drives small, in-range lengths/counts across the u64 region API and
// the i64 evaluator domain; the cast lints do not apply to these bounded values.
#![allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]

use std::path::PathBuf;
use std::sync::OnceLock;

use ck_driver::matcher_eval::{MatcherHarness, build_matcher_harness};
use ck_types::{BoundedEvaluator, Value};

/// The compiled stdlib closure + evaluator provider, built once for the module.
fn harness() -> &'static MatcherHarness {
    static HARNESS: OnceLock<MatcherHarness> = OnceLock::new();
    HARNESS.get_or_init(|| build_matcher_harness(&stdlib_root()))
}

/// One capture's `(offset, len)` span, read back out of the caps region.
#[derive(Debug, PartialEq, Eq)]
struct Span {
    offset: i64,
    len: i64,
}

/// Run `LiteralDSL::match_literal` over `pattern` vs `text`, returning the
/// capture count (or -1) and each capture's read-back span.
fn run_match(pattern: &str, text: &str) -> (i64, Vec<Span>) {
    let h = harness();
    let mut ev = BoundedEvaluator::new(&h.provider);
    ev.set_region_fields(h.region_fields().0, h.region_fields().1);
    let fn_id = h
        .fn_id("LiteralDSL", "match_literal")
        .expect("LiteralDSL::match_literal resolves");

    let pat_region = ev.load_region(pattern.as_bytes()).expect("pattern region");
    let subject = ev.load_region(text.as_bytes()).expect("subject region");
    let caps = ev.empty_region(256).expect("caps region");
    let count = ev
        .evaluate(
            fn_id,
            vec![
                pat_region,
                Value::Int(pattern.len() as i64),
                subject,
                Value::Int(text.len() as i64),
                caps.clone(),
            ],
        )
        .expect("match_literal evaluates");
    let Value::Int(count) = count else {
        panic!("match_literal returned a non-Int: {count:?}");
    };
    let mut spans = Vec::new();
    if count > 0 {
        for k in 0..count as u64 {
            let offset = ev.region_word(&caps, k * 16).expect("cap offset");
            let len = ev.region_word(&caps, k * 16 + 8).expect("cap len");
            spans.push(Span { offset, len });
        }
    }
    (count, spans)
}

/// Run `LiteralDSL::capture_shape` over `pattern`, returning the per-capture tag
/// sequence.
fn run_shape(pattern: &str) -> Vec<i64> {
    let h = harness();
    let mut ev = BoundedEvaluator::new(&h.provider);
    ev.set_region_fields(h.region_fields().0, h.region_fields().1);
    let fn_id = h
        .fn_id("LiteralDSL", "capture_shape")
        .expect("LiteralDSL::capture_shape resolves");

    let pat_region = ev.load_region(pattern.as_bytes()).expect("pattern region");
    let out = ev.empty_region(256).expect("out region");
    let count = ev
        .evaluate(
            fn_id,
            vec![pat_region, Value::Int(pattern.len() as i64), out.clone()],
        )
        .expect("capture_shape evaluates");
    let Value::Int(count) = count else {
        panic!("capture_shape returned a non-Int: {count:?}");
    };
    (0..count as u64)
        .map(|k| ev.region_word(&out, k * 8).expect("tag word"))
        .collect()
}

const COLOR: &str = "<rgb: hex{6}> <a: hex{2}>?";
const MONEY: &str = "<whole: digit+ sep ','> '.' <cents: digit{2}>";
const GEO: &str = "<lat: deg> '°' <latd: NS> ' ' <lon: deg> '°' <lond: EW>";

// ── match_literal ──────────────────────────────────────────────────────────

/// Color, both captures present: `#RRGGBBAA` body `12121200` → 2 captures, the
/// `rgb` hex{6} run and the optional `a` hex{2} run.
#[test]
fn color_full_match_captures_rgb_and_alpha() {
    let (count, spans) = run_match(COLOR, "12121200");
    assert_eq!(count, 2, "two captures for a full #RRGGBBAA body");
    assert_eq!(spans[0], Span { offset: 0, len: 6 }, "rgb = first 6 hex");
    assert_eq!(spans[1], Span { offset: 6, len: 2 }, "a = trailing 2 hex");
}

/// Color, optional absent: `#RRGGBB` body `121212` → 1 capture; the `<a: …>?`
/// Optional is skipped when the text is exhausted.
#[test]
fn color_optional_alpha_absent() {
    let (count, spans) = run_match(COLOR, "121212");
    assert_eq!(count, 1, "one capture when the optional alpha is absent");
    assert_eq!(spans[0], Span { offset: 0, len: 6 });
}

/// Color negative: a non-hex byte in the `rgb` run fails the whole match.
#[test]
fn color_non_hex_is_a_mismatch() {
    let (count, _) = run_match(COLOR, "12X212");
    assert_eq!(count, -1, "an `X` in the hex run is a mismatch");
}

/// Money-US, `$1,000.50`: the `whole` capture spans the whole `1,000` run
/// (separators INCLUDED in the span — stripping is `from_literal`'s job), then a
/// literal `.`, then the two-digit `cents`.
#[test]
fn money_us_full_match_with_separator_run() {
    let (count, spans) = run_match(MONEY, "1,000.50");
    assert_eq!(count, 2);
    assert_eq!(
        spans[0],
        Span { offset: 0, len: 5 },
        "whole = `1,000` (seps in span)"
    );
    assert_eq!(spans[1], Span { offset: 6, len: 2 }, "cents = `50`");
}

/// Money-US negative: a one-digit `cents` fails `digit{2}`.
#[test]
fn money_us_short_cents_is_a_mismatch() {
    let (count, _) = run_match(MONEY, "1,000.5");
    assert_eq!(count, -1, "cents needs exactly two digits");
}

/// Geo, `40.7128°N 74.0060°W`: four captures across the multi-byte `°` (a
/// two-byte UTF-8 sequence the `Char('°')` matches byte-wise), the `deg`
/// sub-pattern, and the `NS`/`EW` alternations.
#[test]
fn geo_full_match_across_multibyte_degree() {
    let (count, spans) = run_match(GEO, "40.7128°N 74.0060°W");
    assert_eq!(count, 4, "lat, latd, lon, lond");
    assert_eq!(spans[0], Span { offset: 0, len: 7 }, "lat = 40.7128");
    assert_eq!(
        spans[1],
        Span { offset: 9, len: 1 },
        "latd = N (past the 2-byte °)"
    );
    assert_eq!(spans[2], Span { offset: 11, len: 7 }, "lon = 74.0060");
    assert_eq!(spans[3], Span { offset: 20, len: 1 }, "lond = W");
}

// ── capture_shape ──────────────────────────────────────────────────────────

/// Color tags: `rgb` (hex run) → Int(0), `a` (optional hex) → Option<Int>(10).
#[test]
fn color_capture_shape_tags() {
    assert_eq!(run_shape(COLOR), vec![0, 10]);
}

/// Money tags: `whole` (digit+sep) → Int(0), `cents` (digit{2}) → Int(0).
#[test]
fn money_capture_shape_tags() {
    assert_eq!(run_shape(MONEY), vec![0, 0]);
}

/// Geo tags: `lat` (deg) → Float(1), `latd` (NS) → Char(2), `lon` → Float(1),
/// `lond` (EW) → Char(2).
#[test]
fn geo_capture_shape_tags() {
    assert_eq!(run_shape(GEO), vec![1, 2, 1, 2]);
}

/// The repo root, four parents above this crate's manifest dir.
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
