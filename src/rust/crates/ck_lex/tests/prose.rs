//! Module prose blocks (`"""…"""`) — the mandatory header narrative
//! ([modules.md](../../../../docs/modules.md)). The lexer reads the whole run
//! as one opaque, multi-line [`SyntaxKind::ProseBlock`] token, distinct from a
//! `"`/`""` string literal and trivia at parse level. These pin the contract:
//! the triple-quote open, multi-line spans, embedded one/two quotes, the empty
//! block, the `""`-vs-`"""` boundary, and unterminated recovery.
//!
//! They live in their own integration file (not `src/tests.rs`) so the token
//! catalogue's unit-test file stays under the architectural file-LoC cap.

use ck_lex::{SyntaxKind, lex};
use ck_span::FileId;

/// The token kinds `src` lexes to (Eof included), the shape `src/tests.rs`'s
/// `kinds` helper uses.
fn kinds(src: &str) -> Vec<SyntaxKind> {
    lex(FileId(0), src)
        .tokens
        .into_iter()
        .map(|t| t.kind)
        .collect()
}

#[test]
fn prose_block_single_line() {
    assert_eq!(
        kinds("\"\"\"a module\"\"\""),
        vec![SyntaxKind::ProseBlock, SyntaxKind::Eof],
    );
}

#[test]
fn prose_block_spans_newlines_as_one_token() {
    let out = lex(FileId(0), "\"\"\"line one\nline two\n\"\"\"");
    assert_eq!(out.tokens[0].kind, SyntaxKind::ProseBlock);
    assert_eq!(out.tokens[1].kind, SyntaxKind::Eof, "one token, not split");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

#[test]
fn prose_block_holds_embedded_quotes() {
    // One or two `"` inside are content; only `"""` closes the block.
    assert_eq!(
        kinds("\"\"\"says \"hi\" and \"\" there\"\"\""),
        vec![SyntaxKind::ProseBlock, SyntaxKind::Eof],
    );
}

#[test]
fn empty_prose_block_is_one_token() {
    // `""""""` is an empty prose block (open `"""` immediately closed), not
    // three empty strings.
    assert_eq!(
        kinds("\"\"\"\"\"\""),
        vec![SyntaxKind::ProseBlock, SyntaxKind::Eof],
    );
}

#[test]
fn double_quote_is_still_an_empty_string_not_prose() {
    // The `""`-vs-`"""` boundary: exactly two quotes is the empty string.
    assert_eq!(kinds("\"\""), vec![SyntaxKind::StringLit, SyntaxKind::Eof]);
}

#[test]
fn unterminated_prose_block_diagnoses_e0003() {
    let out = lex(FileId(0), "\"\"\"never closed\nmore text");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0003");
}

#[test]
fn prose_block_follows_a_module_header() {
    // The header shape: `mod Foo` then the prose. The prose is one token the
    // parser treats as trivia, so the `mod`/`Foo` tokens are unaffected.
    let ks = kinds("mod Foo\n\"\"\"the module\"\"\"\n");
    assert!(ks.contains(&SyntaxKind::Mod));
    assert!(ks.contains(&SyntaxKind::ProseBlock));
}
