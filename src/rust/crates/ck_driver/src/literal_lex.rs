//! The driver's **exotic-literal matcher** (`plan_literals` §5) — the capability
//! `ck_lex` is handed so an app's `#12121200` / `2026-07-20` becomes one
//! `TypedLit` token. It holds the settled `LiteralClaims` table plus the
//! bounded-evaluator harness and drives `LiteralDSL::match_literal` (the CkLang
//! matcher, run at compile time) over a candidate lexeme. `ck_lex` stays
//! content-free: marker POSITION + TEXT and the pattern are read off the settled
//! table (source bytes), never a Rust `# -> Color` map (§0).
//!
//! Marker dispatch (`plan_literals` §6·2): a **prefix** marker dispatches on
//! sight (strip it, match the pattern against the body); an **embedded** /
//! **suffix** marker means a numeric-led speculative scan, then the pattern
//! validates and disambiguates (`2026-07-20` = `Date` vs `5-3` = ordinary
//! tokens). Every path is content-free — the marker strings drive it.

// The evaluator/region API works in a bounded u64 address / i64 value domain,
// and the claim index is bounded by the settled claim count (a handful); neither
// the short candidate lexemes, the capture counts, nor the claim index ever
// approaches the cast boundaries. Allowed module-wide with this justification
// (global rule 4).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use ck_lex::{LiteralMatch, LiteralMatcher};
use ck_types::{BoundedEvaluator, Value};

use crate::compile::literal_claims::{LiteralClaim, LiteralClaimTable};
use crate::matcher_eval::MatcherHarness;

/// A claim matcher over one settled table + harness. Borrows both, so the SAME
/// harness serves settle, lex, and (later) the fold — the shared seam debt #72
/// closes at.
pub struct ClaimMatcher<'a> {
    claims: &'a [LiteralClaim],
    harness: &'a MatcherHarness,
}

impl<'a> ClaimMatcher<'a> {
    /// Build a matcher over the settled `table` and the compiled `harness` (the
    /// one that ran `capture_shape` at settle time).
    #[must_use]
    pub fn new(table: &'a LiteralClaimTable, harness: &'a MatcherHarness) -> Self {
        Self {
            claims: table.claims(),
            harness,
        }
    }

    /// Run `LiteralDSL::match_literal(pattern, text)` through the bounded
    /// evaluator; `true` iff the WHOLE `text` matches the pattern (a capture
    /// count `>= 0`). This is the CkLang matcher deciding, not Rust.
    fn is_full_match(&self, pattern: &str, text: &str) -> bool {
        let Some(fn_id) = self.harness.fn_id("LiteralDSL", "match_literal") else {
            return false;
        };
        let mut ev = BoundedEvaluator::new(&self.harness.provider);
        let (off, size) = self.harness.region_fields();
        ev.set_region_fields(off, size);
        let (Ok(pat), Ok(sub), Ok(caps)) = (
            ev.load_region(pattern.as_bytes()),
            ev.load_region(text.as_bytes()),
            ev.empty_region(256),
        ) else {
            return false;
        };
        let args = vec![
            pat,
            Value::Int(pattern.len() as i64),
            sub,
            Value::Int(text.len() as i64),
            caps,
        ];
        matches!(ev.evaluate(fn_id, args), Ok(Value::Int(n)) if n >= 0)
    }

    /// Try one claim at `start`. Returns the matched byte length (from `start`,
    /// marker included) on a full match, else `None`. The marker POSITION picks
    /// the strategy; the pattern (run by `is_full_match`) is the arbiter.
    fn try_claim(&self, src: &str, start: usize, claim: &LiteralClaim) -> Option<usize> {
        let bytes = src.as_bytes();
        for marker in &claim.markers {
            let matched = match marker.position.as_str() {
                // Prefix (`#`, `$`, `€`): strip the marker, match the body.
                "Prefix" if src[start..].starts_with(&marker.text) => {
                    let body_start = start + marker.text.len();
                    let body_end = body_start + body_len(bytes, body_start);
                    let body = &src[body_start..body_end];
                    self.is_full_match(&claim.pattern, body)
                        .then_some(body_end - start)
                }
                // Embedded (`-`, `:`, `°`, `T`): numeric-led; the marker is IN
                // the pattern, so match the whole scanned lexeme. The scan must
                // contain the marker for the claim to plausibly apply.
                "Embedded" if start < bytes.len() && bytes[start].is_ascii_digit() => {
                    let end = start + body_len(bytes, start);
                    let lexeme = &src[start..end];
                    (lexeme.contains(marker.text.as_str())
                        && self.is_full_match(&claim.pattern, lexeme))
                    .then_some(end - start)
                }
                // Suffix (`USD`, `s`, `ms`): numeric-led; strip the trailing
                // marker, match the numeric body before it.
                "Suffix" if start < bytes.len() && bytes[start].is_ascii_digit() => {
                    let end = start + body_len(bytes, start);
                    let lexeme = &src[start..end];
                    lexeme.strip_suffix(marker.text.as_str()).and_then(|body| {
                        self.is_full_match(&claim.pattern, body)
                            .then_some(end - start)
                    })
                }
                _ => None,
            };
            if matched.is_some() {
                return matched;
            }
        }
        None
    }
}

impl LiteralMatcher for ClaimMatcher<'_> {
    fn try_match(&self, src: &str, start: usize) -> Option<LiteralMatch> {
        for (i, claim) in self.claims.iter().enumerate() {
            if let Some(len) = self.try_claim(src, start, claim) {
                return Some(LiteralMatch {
                    len,
                    claim: i as u32,
                });
            }
        }
        None
    }
}

/// The length of a literal BODY starting at `from`: the maximal run of
/// body bytes — ASCII alphanumerics, the embedded separators `. : -`, `_`, and
/// any non-ASCII continuation byte (a multi-byte marker like `°`). Stops at a
/// space or a structural delimiter, so an exotic literal ends where an ordinary
/// token boundary would. (A space-bearing claim like `Geo` needs the richer
/// scan of `plan_literals` §6·4 — a later slice.)
fn body_len(bytes: &[u8], from: usize) -> usize {
    let mut i = from;
    while i < bytes.len() && is_body_byte(bytes[i]) {
        i += 1;
    }
    i - from
}

/// Whether `b` can appear inside an exotic-literal body (see [`body_len`]).
fn is_body_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b':' | b'-' | b'_') || b >= 0x80
}
