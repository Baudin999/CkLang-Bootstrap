//! Exotic-literal dispatch (`plan_literals` §5): the lexer, handed a
//! [`LiteralMatcher`], emits ONE `TypedLit` token + a span-keyed side-record for
//! a claimed literal and is byte-for-byte identical to plain [`lex`] elsewhere.
//! An integration test (public API only) so the front-end floor-drift lock never
//! scans this fixture's `#` needle.

use ck_lex::{LiteralMatch, LiteralMatcher, SyntaxKind, lex, lex_with_matcher};
use ck_span::FileId;

/// A fake matcher standing in for the driver's harness-driven one: it claims a
/// `#` followed by exactly six hex digits as claim 7. The lexer knows none of
/// this content — it only asks "does a claimed literal start here?".
struct HashSixHex;

impl LiteralMatcher for HashSixHex {
    fn try_match(&self, src: &str, start: usize) -> Option<LiteralMatch> {
        let b = src.as_bytes();
        if b.get(start) != Some(&b'#') {
            return None;
        }
        (b.len() >= start + 7 && b[start + 1..start + 7].iter().all(u8::is_ascii_hexdigit))
            .then_some(LiteralMatch { len: 7, claim: 7 })
    }
}

#[test]
fn matcher_emits_one_typed_lit_token_and_side_record() {
    let src = "let c = #12abEF + 1";
    let out = lex_with_matcher(FileId(0), src, &HashSixHex);
    let kinds: Vec<_> = out.tokens.iter().map(|t| t.kind).collect();
    assert!(
        kinds.contains(&SyntaxKind::TypedLit),
        "a claimed literal emits a TypedLit token: {kinds:?}"
    );
    assert_eq!(out.typed_literals.len(), 1, "one side-record");
    let rec = out.typed_literals[0];
    assert_eq!(rec.claim, 7);
    assert_eq!(
        &src[rec.span.start.0 as usize..rec.span.end.0 as usize],
        "#12abEF"
    );
    // `1` still lexes as an IntLit — non-claim bytes are untouched.
    assert!(kinds.contains(&SyntaxKind::IntLit));
}

#[test]
fn matcher_none_lexes_byte_for_byte_like_plain_lex() {
    // A source with no claim trigger must tokenize identically with or without
    // the matcher — the injected capability is inert on ordinary tokens.
    let src = "fn add = 2 + 40";
    let plain = lex(FileId(0), src).tokens;
    let matched = lex_with_matcher(FileId(0), src, &HashSixHex);
    assert_eq!(plain, matched.tokens);
    assert!(matched.typed_literals.is_empty());
}
