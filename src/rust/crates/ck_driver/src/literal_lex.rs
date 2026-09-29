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
//!
//! Where the lexeme ENDS is the pattern's call too ([`window_ends`]): the scan
//! offers a window that ends at an ordinary token boundary, widened by the
//! characters the CLAIM'S OWN pattern spells and no others, and the pattern is
//! run over that tail longest-first. `Money`'s `1,000.50` and `Geo`'s
//! space-separated pair reach the pattern that way, while `[$1.50, $2.50]` still
//! stops at each comma — because the pattern says so, not because a byte class
//! did.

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

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ck_diag::Diagnostic;
use ck_hir::{FnId, IntRefusal, Symbol};
use ck_lex::{LiteralMatch, LiteralMatcher};
use ck_load::LoadedProject;
use ck_span::Span;
use ck_types::{BoundedEvaluator, EvalError, LeafRefusal, Ty, Value};

use crate::compile::literal_claims::{LiteralClaim, LiteralClaimTable, shape_tags};
use crate::load::FileDiagnostics;
use crate::matcher_eval::MatcherHarness;

/// Why [`ClaimMatcher::fold`] returned no word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FoldRefusal {
    /// The fold is outside what the bounded evaluator runs today. The literal
    /// lowers fail-soft (`codegen: Unsupported`); the debt is the evaluator's.
    Parked,
    /// The fold ran and one of its integer leaves had no answer at the scalar
    /// it runs at. The debt is the literal's: it names a value no word holds
    /// (E0758).
    Refused(LeafRefusal),
}

/// Every app-owned claimed literal, folded ONCE per compile
/// ([`ClaimMatcher::fold_app_literals`]): the words, for the emit to lower, and
/// the E0758 refusals, for the front end to report. The build, `ckc check` and
/// the test build each read the one fold rather than folding again.
pub(crate) struct AppLiteralFolds {
    /// Each folded literal's span → its claim's index and representation word.
    pub(crate) words: HashMap<Span, (usize, i64)>,
    /// Each refused literal's file and its E0758.
    refused: Vec<(PathBuf, Diagnostic)>,
}

impl AppLiteralFolds {
    /// **E0758**: add every refusal to the front-end `diagnostics`, into its
    /// file's bucket. `$92233720368547759.00` is a `Money<USD>` whose
    /// minor-unit count is past `i64::MAX`: the literal names a value no word
    /// holds, so the program stops here rather than run on a wrapped one
    /// (Law 4).
    pub(crate) fn add_refusals(
        &self,
        diagnostics: &mut Vec<FileDiagnostics>,
        loaded: &LoadedProject,
    ) {
        for (path, refusal) in &self.refused {
            if let Some(file) = diagnostics.iter_mut().find(|d| &d.path == path) {
                file.diagnostics.push(refusal.clone());
                continue;
            }
            // A clean file carries no entry, so its bucket is created here.
            let Some(f) = loaded.module_files().find(|f| &f.path == path) else {
                continue;
            };
            diagnostics.push(FileDiagnostics {
                path: f.path.clone(),
                src: f.src.clone(),
                written_src: f.written_src.clone(),
                diagnostics: vec![refusal.clone()],
            });
        }
        // Every consumer walks the list in path order.
        diagnostics.sort_by(|a, b| a.path.cmp(&b.path));
    }
}

/// A claim matcher over one settled table + harness. Borrows both, so the SAME
/// harness serves settle, lex, and (later) the fold — the shared seam debt #72
/// closes at.
pub struct ClaimMatcher<'a> {
    claims: &'a [LiteralClaim],
    /// Per claim, in `claims` order: the literal characters that claim's OWN
    /// pattern names ([`pattern_chars`]) — the bytes its window may cross on
    /// top of the ordinary token-boundary set. Computed ONCE here, not at each
    /// of the thousands of candidate lexemes a file offers.
    extra_body: Vec<Vec<u8>>,
    harness: &'a MatcherHarness,
    /// The CkLang matcher's [`FnId`], resolved ONCE here rather than at each of
    /// the thousands of candidate lexemes a file offers it.
    matcher_fn: Option<FnId>,
}

impl<'a> ClaimMatcher<'a> {
    /// Build a matcher over the settled `table` and the compiled `harness` (the
    /// one that ran `capture_shape` at settle time).
    #[must_use]
    pub fn new(table: &'a LiteralClaimTable, harness: &'a MatcherHarness) -> Self {
        let claims = table.claims();
        Self {
            claims,
            extra_body: claims.iter().map(|c| pattern_chars(&c.pattern)).collect(),
            harness,
            matcher_fn: harness.fn_id("LiteralDSL", "match_literal"),
        }
    }

    /// Run `LiteralDSL::match_literal(pattern, text)` through the bounded
    /// evaluator ONCE, returning each capture's `(offset, len)` span read back
    /// out of the caps region (the 2-word-per-capture ABI the matcher writes).
    /// `Some` iff the WHOLE `text` matches the pattern (a capture count `>= 0`)
    /// — this is the CkLang matcher deciding, not Rust.
    ///
    /// The spans are the same ones the match already computed into the region,
    /// so deciding *whether* it matched and reading *what* it captured are one
    /// evaluation, never two or three.
    fn match_spans(&self, pattern: &str, text: &str) -> Option<Vec<(usize, usize)>> {
        let fn_id = self.matcher_fn?;
        let mut ev = BoundedEvaluator::new(&self.harness.provider);
        let (off, size) = self.harness.region_fields();
        ev.set_region_fields(off, size);
        let pat = ev.load_region(pattern.as_bytes()).ok()?;
        let sub = ev.load_region(text.as_bytes()).ok()?;
        let caps = ev.empty_region(256).ok()?;
        let args = vec![
            pat,
            Value::Int(pattern.len() as i64),
            sub,
            Value::Int(text.len() as i64),
            caps.clone(),
        ];
        let Ok(Value::Int(count)) = ev.evaluate(fn_id, args) else {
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

    /// Whether the WHOLE `text` matches `pattern` — the lexer's arbiter, which
    /// needs only the verdict [`Self::match_spans`] already carries.
    fn is_full_match(&self, pattern: &str, text: &str) -> bool {
        self.match_spans(pattern, text).is_some()
    }

    /// Try one claim at `start`, with `extra` the claim's own pattern characters
    /// ([`pattern_chars`]). Returns the matched byte length (from `start`, marker
    /// included) on a full match, else `None`. The marker POSITION picks the
    /// strategy and the scan; the pattern (run by `is_full_match`) is the arbiter
    /// — including over where the lexeme ENDS, across the window's widened tail
    /// ([`window_ends`]).
    fn try_claim(
        &self,
        src: &str,
        start: usize,
        claim: &LiteralClaim,
        extra: &[u8],
    ) -> Option<usize> {
        let bytes = src.as_bytes();
        let numeric_led = start < bytes.len() && bytes[start].is_ascii_digit();
        for marker in &claim.markers {
            // Prefix (`#`, `$`, `€`): dispatch on sight, scan the body after the
            // marker. Embedded (`-`, `:`, `°`, `T`) and Suffix (`USD`, `s`, `ms`)
            // are numeric-led speculative scans from the cursor itself.
            let from = match marker.position.as_str() {
                "Prefix" if src[start..].starts_with(&marker.text) => start + marker.text.len(),
                "Embedded" | "Suffix" if numeric_led => start,
                _ => continue,
            };
            let (base, wide) = window_ends(bytes, from, extra);
            for end in (base..=wide).rev() {
                if !src.is_char_boundary(end) {
                    continue;
                }
                let text = &src[from..end];
                let hit = match marker.position.as_str() {
                    // The marker is already stripped by `from`.
                    "Prefix" => self.is_full_match(&claim.pattern, text),
                    // The marker is IN the pattern, so the whole lexeme is matched;
                    // the scan must contain it for the claim to plausibly apply.
                    "Embedded" => {
                        text.contains(marker.text.as_str())
                            && self.is_full_match(&claim.pattern, text)
                    }
                    // Strip the trailing marker, match the body before it.
                    _ => text
                        .strip_suffix(marker.text.as_str())
                        .is_some_and(|body| self.is_full_match(&claim.pattern, body)),
                };
                if hit {
                    return Some(end - start);
                }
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
    /// [`FoldRefusal::Refused`] when one of the fold's integer leaves has no
    /// answer at its scalar: `$92233720368547759.00`'s `whole * 100` is past
    /// `i64::MAX`, and no word stands for it. The caller turns that into E0758.
    ///
    /// [`FoldRefusal::Parked`] when any step is outside the folded set, so the
    /// caller lowers the literal fail-soft. Three ways that happens today, all
    /// measured:
    ///
    /// - an OPTIONAL capture (debt #71) — `tag_to_ty` types it `Ty::Unknown` and
    ///   `Ty::named_tuple` then poisons the whole synthesized record, so the
    ///   `NamedTuple` binding below fails and there are no field symbols at all
    ///   (`Color`'s `<a>?`, every `TimeSpan` group);
    /// - a capture the decode has no arm for (a sub-pattern tag);
    /// - a fold BODY the bounded evaluator has no form for — `Geo`'s named-tuple
    ///   construction is `NotEvaluable("expr")`, though its float arithmetic
    ///   (`Types::signed`) runs clean.
    ///
    /// # Errors
    /// The [`FoldRefusal`] saying why no word came back.
    pub fn fold(&self, lexeme: &str, claim: &LiteralClaim) -> Result<i64, FoldRefusal> {
        let (fold_fn, record) = self.fold_input(lexeme, claim).ok_or(FoldRefusal::Parked)?;
        let mut ev = BoundedEvaluator::new(&self.harness.provider);
        let (off, size) = self.harness.region_fields();
        ev.set_region_fields(off, size);
        match ev.evaluate(fold_fn, vec![Value::Record(record)]) {
            // A bare scalar fold, or a newtype-ctor wrap (`Date(days)`) whose one
            // payload word IS the representation (`plan_literals` §5).
            Ok(Value::Int(n)) => Ok(n),
            Ok(Value::Variant { payload, .. }) => match payload.as_slice() {
                [Value::Int(n)] => Ok(*n),
                _ => Err(FoldRefusal::Parked),
            },
            Err(EvalError::Refused(refusal)) => Err(FoldRefusal::Refused(refusal)),
            _ => Err(FoldRefusal::Parked),
        }
    }

    /// The claim's fold fn and the `from_literal` param record built from
    /// `lexeme`'s captures, or `None` when the literal parks before its fold
    /// runs (see [`Self::fold`]).
    fn fold_input(
        &self,
        lexeme: &str,
        claim: &LiteralClaim,
    ) -> Option<(FnId, Vec<(Symbol, Value)>)> {
        let (body, spans) = self.body_and_spans(lexeme, claim)?;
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
        Some((*claim.fold_fns.first()?, record))
    }

    /// Fold every app-owned claimed literal once: the words the emit lowers
    /// and the E0758 refusals the front end reports ([`AppLiteralFolds`]). A
    /// parked literal is in neither; it lowers fail-soft.
    pub(crate) fn fold_app_literals(
        &self,
        loaded: &LoadedProject,
        app_root: &Path,
    ) -> AppLiteralFolds {
        let mut folds = AppLiteralFolds {
            words: HashMap::new(),
            refused: Vec::new(),
        };
        for f in loaded.module_files() {
            if !f.path.starts_with(app_root) {
                continue;
            }
            for tl in &f.typed_literals {
                let index = tl.claim as usize;
                let Some(claim) = self.claims.get(index) else {
                    continue;
                };
                let lexeme = &f.src[tl.span.start.to_usize()..tl.span.end.to_usize()];
                match self.fold(lexeme, claim) {
                    Ok(bits) => {
                        folds.words.insert(tl.span, (index, bits));
                    }
                    Err(FoldRefusal::Refused(refusal)) => {
                        let why = self.describe(refusal);
                        let e0758 = e0758_fold_refused(lexeme, &claim.type_key, &why, tl.span);
                        folds.refused.push((f.path.clone(), e0758));
                    }
                    Err(FoldRefusal::Parked) => {}
                }
            }
        }
        folds
    }

    /// A refused leaf, named for a diagnostic: "`imul` at `i64` overflows".
    fn describe(&self, refusal: LeafRefusal) -> String {
        let interner = &self.harness.interner;
        let scalar = interner.resolve(interner.type_data(refusal.scalar).name);
        let Some(leaf) = refusal.leaf else {
            return format!("a conversion carries a value `{scalar}` does not hold");
        };
        let leaf = interner.resolve(interner.fn_data(leaf).name);
        let what = match refusal.why {
            IntRefusal::Overflow => "has no answer that fits",
            IntRefusal::ShiftPastWidth => "shifts past the width of",
            IntRefusal::DivideByZero => "divides by zero at",
        };
        format!("`{leaf}` {what} `{scalar}`")
    }

    /// The literal BODY the pattern matches — for the first marker that fits
    /// `lexeme` — together with the capture spans that match segmented: a
    /// `Prefix` is stripped, an `Embedded` marker keeps the whole lexeme (the
    /// marker lives inside the pattern), a `Suffix` is stripped. The pattern is
    /// the arbiter, the same one the lexer used, so the fold segments exactly
    /// what the lexer accepted — and it runs ONCE, deciding the marker and
    /// yielding the segmentation in the same evaluation.
    fn body_and_spans<'b>(
        &self,
        lexeme: &'b str,
        claim: &LiteralClaim,
    ) -> Option<(&'b str, Vec<(usize, usize)>)> {
        for marker in &claim.markers {
            let body = match marker.position.as_str() {
                "Prefix" => lexeme.strip_prefix(marker.text.as_str()),
                "Embedded" => Some(lexeme).filter(|l| l.contains(marker.text.as_str())),
                "Suffix" => lexeme.strip_suffix(marker.text.as_str()),
                _ => None,
            };
            if let Some(body) = body
                && let Some(spans) = self.match_spans(&claim.pattern, body)
            {
                return Some((body, spans));
            }
        }
        None
    }
}

/// **E0758** — a claimed literal whose `from_literal` fold reaches an integer
/// leaf with no answer at its scalar, named by `why` ("`imul` has no answer
/// that fits `i64`").
fn e0758_fold_refused(lexeme: &str, type_key: &str, why: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0758",
        format!(
            "literal `{lexeme}` is out of range for `{type_key}`: in its `from_literal` \
             fold, {why}"
        ),
        primary,
    )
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
        for (i, (claim, extra)) in self.claims.iter().zip(&self.extra_body).enumerate() {
            if let Some(len) = self.try_claim(src, start, claim, extra) {
                return Some(LiteralMatch {
                    len,
                    claim: i as u32,
                });
            }
        }
        None
    }
}

/// The literal characters a claim's OWN pattern names — every byte inside a
/// quoted segment (`'.'`, `','`, `' '`, `'°'`), which is the one spelling the DSL
/// gives a verbatim character, whether it stands alone (`'.'`) or as a separator
/// (`digit+ sep ','`). Content-driven: read off the pattern SOURCE, never a Rust
/// table keyed on a type. A claim whose pattern names only ordinary body
/// characters (every temporal claim, `Color`) contributes nothing and scans
/// exactly as before.
fn pattern_chars(pattern: &str) -> Vec<u8> {
    pattern
        .split('\'')
        .skip(1)
        .step_by(2)
        .flat_map(str::bytes)
        .collect()
}

/// The two ends of a claim's scan window at `from`, `(base, wide)`:
///
/// - **base** — the maximal run of ordinary body bytes (ASCII alphanumerics, the
///   embedded separators `. : -`, `_`, and any non-ASCII continuation byte such
///   as a multi-byte `°`). It stops at a space or a structural delimiter, so a
///   literal ends where an ordinary token boundary would.
/// - **wide** — the same run also crossing the claim's own pattern characters
///   (`extra`). `Money`'s `','` and `Geo`'s `' '` are inside their literals and
///   would otherwise end the scan one byte in.
///
/// `base <= wide` always, and they are EQUAL unless the claim's pattern actually
/// names a non-body character. The caller walks the end positions from `wide`
/// down to `base`, so the pattern — not a byte class — decides where the lexeme
/// ends, and only across the tail the claim itself asked for. That is why
/// `[$1.50, $2.50]` still lexes: the widened window `1.50,` is offered first, the
/// pattern refuses it, and `1.50` is next.
fn window_ends(bytes: &[u8], from: usize, extra: &[u8]) -> (usize, usize) {
    let mut base = from;
    while base < bytes.len() && is_body_byte(bytes[base]) {
        base += 1;
    }
    let mut wide = base;
    while wide < bytes.len() && (is_body_byte(bytes[wide]) || extra.contains(&bytes[wide])) {
        wide += 1;
    }
    (base, wide)
}

/// Whether `b` can appear inside an exotic-literal body (see [`window_ends`]).
fn is_body_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b':' | b'-' | b'_') || b >= 0x80
}
