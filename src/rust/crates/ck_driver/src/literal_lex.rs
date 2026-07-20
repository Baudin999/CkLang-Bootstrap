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

use ck_hir::Symbol;
use ck_lex::{LiteralMatch, LiteralMatcher};
use ck_types::{BoundedEvaluator, Ty, Value};

use crate::compile::literal_claims::{LiteralClaim, LiteralClaimTable, shape_tags};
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

    /// Const-fold a matched exotic literal to its representation word
    /// (`plan_literals` §5, slice 8d-i·b): strip the marker to the body, run
    /// `LiteralDSL::match_literal` to segment the captures, decode each capture's
    /// text to a `Value` by its shape tag, build the `from_literal` param record
    /// with the harness-interned field symbols the fold body reads by name, and
    /// `evaluate` the claim's fold over it — unwrapping the newtype-ctor result to
    /// the representation bits. Content stays in CkLang: the shapes come from the
    /// matcher, the fold IS the `from_literal` body, and Rust only moves bytes.
    ///
    /// `None` when any step is outside the folded set (a capture the evaluator
    /// cannot decode, an optional capture — debt #71, so `Color`'s `<a>?` parks —
    /// or a fold the evaluator cannot run, e.g. `Geo`'s float arithmetic), so the
    /// caller lowers the literal fail-soft.
    #[must_use]
    pub fn fold(&self, lexeme: &str, claim: &LiteralClaim) -> Option<i64> {
        let body = self.body_of(lexeme, claim)?;
        let spans = self.capture_spans(&claim.pattern, body)?;
        let tags = shape_tags(self.harness, &claim.pattern)?;
        // The synthesized captures record carries the field symbols already
        // interned in the harness interner — the SAME symbols the `from_literal`
        // body's `x.field` access resolves against, so the built record's fields
        // match. Its arity must line up with the segmented captures; an absent
        // optional (fewer spans) parks the claim (debt #71).
        let Some(Ty::NamedTuple(fields)) = &claim.captures else {
            return None;
        };
        if spans.len() != tags.len() || fields.len() != tags.len() {
            return None;
        }
        let mut record: Vec<(Symbol, Value)> = Vec::with_capacity(tags.len());
        for (i, &tag) in tags.iter().enumerate() {
            let (off, len) = spans[i];
            let value = decode_capture(tag, body.get(off..off + len)?)?;
            record.push((fields[i].0, value));
        }
        let fold_fn = *claim.fold_fns.first()?;
        let mut ev = BoundedEvaluator::new(&self.harness.provider);
        let (off, size) = self.harness.region_fields();
        ev.set_region_fields(off, size);
        match ev.evaluate(fold_fn, vec![Value::Record(record)]).ok()? {
            // A bare scalar fold, or a newtype-ctor wrap (`Date(days)`) whose one
            // payload word IS the representation (`plan_literals` §5).
            Value::Int(n) => Some(n),
            Value::Variant { payload, .. } => match payload.as_slice() {
                [Value::Int(n)] => Some(*n),
                _ => None,
            },
            _ => None,
        }
    }

    /// The literal BODY the pattern matches, for the first marker that fits
    /// `lexeme`: a `Prefix` is stripped, an `Embedded` marker keeps the whole
    /// lexeme (the marker lives inside the pattern), a `Suffix` is stripped. The
    /// pattern (via `is_full_match`) confirms the fit — the same arbiter the lexer
    /// used, so the fold segments exactly what the lexer accepted.
    fn body_of<'b>(&self, lexeme: &'b str, claim: &LiteralClaim) -> Option<&'b str> {
        for marker in &claim.markers {
            let body = match marker.position.as_str() {
                "Prefix" => lexeme.strip_prefix(marker.text.as_str()),
                "Embedded" => Some(lexeme).filter(|l| l.contains(marker.text.as_str())),
                "Suffix" => lexeme.strip_suffix(marker.text.as_str()),
                _ => None,
            };
            if let Some(body) = body
                && self.is_full_match(&claim.pattern, body)
            {
                return Some(body);
            }
        }
        None
    }

    /// Run `LiteralDSL::match_literal(pattern, body)` and read each capture's
    /// `(offset, len)` span back out of the caps region (the 2-word-per-capture
    /// ABI the matcher writes, mirroring the `matcher_eval_run` idiom). `None` on
    /// a non-match (`count < 0`) or an evaluator failure.
    fn capture_spans(&self, pattern: &str, body: &str) -> Option<Vec<(usize, usize)>> {
        let fn_id = self.harness.fn_id("LiteralDSL", "match_literal")?;
        let mut ev = BoundedEvaluator::new(&self.harness.provider);
        let (off, size) = self.harness.region_fields();
        ev.set_region_fields(off, size);
        let pat = ev.load_region(pattern.as_bytes()).ok()?;
        let sub = ev.load_region(body.as_bytes()).ok()?;
        let caps = ev.empty_region(256).ok()?;
        let count = ev
            .evaluate(
                fn_id,
                vec![
                    pat,
                    Value::Int(pattern.len() as i64),
                    sub,
                    Value::Int(body.len() as i64),
                    caps.clone(),
                ],
            )
            .ok()?;
        let Value::Int(count) = count else {
            return None;
        };
        if count < 0 {
            return None;
        }
        (0..count as u64)
            .map(|k| {
                let o = ev.region_word(&caps, k * 16).ok()?;
                let l = ev.region_word(&caps, k * 16 + 8).ok()?;
                Some((o as usize, l as usize))
            })
            .collect()
    }
}

/// Decode one capture's body text to a [`Value`] by its shape tag (`LiteralDSL`'s
/// capture-typing table: `0`=Int, `1`=Float, `2`=Char). An Int capture may carry
/// grouping separators the pattern admitted (`1,000`) — they are dropped to the
/// bare digits, exactly the "stripping is `from_literal`'s job" contract read as
/// the decode's job. An optional (`≥10`) or sub-pattern (`<0`) tag is outside the
/// fold (debt #71) — `None`, so the caller parks the claim.
fn decode_capture(tag: i64, text: &str) -> Option<Value> {
    match tag {
        0 => {
            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
            digits.parse::<i64>().ok().map(Value::Int)
        }
        1 => text.parse::<f64>().ok().map(Value::Float),
        2 => text
            .chars()
            .next()
            .map(|c| Value::Int(i64::from(u32::from(c)))),
        _ => None,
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
