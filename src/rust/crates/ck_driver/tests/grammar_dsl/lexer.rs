//! **The IST side: `ck_lex`'s own tables, read as source.**
//!
//! `Grammar.ckx` declares the language's vocabulary and alphabet; this module
//! reads what the lexer can actually emit, so the two can be reconciled in both
//! directions. It is the half of `plan_grammar.md` §3.1 that this plan
//! RECONCILES with rather than replaces — replacing `ck_lex`'s tables with the
//! grammar's is Stage 2+ (open debt #48), and until then a gate is what keeps
//! the two descriptions from drifting.
//!
//! The tables are read as SOURCE, not called: `keyword_lookup` is `pub(crate)`
//! and `scan_punct_or_error` is a private method, so no API reaches them — and
//! reading the bytes the next author edits is the same discipline this module's
//! sibling applies to `Grammar.ckx` itself.

use std::collections::BTreeSet;
use std::fs;

use super::{repo_root, strip_comments};

/// One file of the lexer crate, read as text.
///
/// The lexer's tables are read as SOURCE, not called: `keyword_lookup` is
/// `pub(crate)` and `scan_punct_or_error` is a private method, so no API reaches
/// them — and reading the bytes the next author edits is the same discipline
/// this module applies to `Grammar.ckx` itself.
fn lexer_src(file: &str) -> String {
    let path = repo_root()
        .join("src")
        .join("rust")
        .join("crates")
        .join("ck_lex")
        .join("src")
        .join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read the lexer table {file}: {e}"))
}

/// **The lexer's keyword vocabulary** — every `b"…"` pattern of
/// `ck_lex/src/keywords.rs`'s `keyword_lookup`.
///
/// This is the IST half of `plan_grammar.md` §3.1: "the closed set of `Tok(…)`
/// spellings across all productions IS the keyword/punctuation list. No keyword
/// exists that no production mentions."
pub fn lexer_keywords() -> BTreeSet<String> {
    let src = lexer_src("keywords.rs");
    let mut out = BTreeSet::new();
    let mut at = 0usize;
    while let Some(found) = src[at..].find("b\"") {
        let start = at + found + 2;
        let Some(close) = src[start..].find('"') else {
            break;
        };
        let word = &src[start..start + close];
        if !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
            out.insert(word.to_owned());
        }
        at = start + close + 1;
    }
    assert!(!out.is_empty(), "no keywords read from the lexer table");
    out
}

/// **The lexer's glyph vocabulary** — every punctuation spelling `ck_lex` can
/// emit, read from the two places that hold it.
///
/// FINDING (2026-08-13): the glyph table is not one table. `scan_punct_or_error`
/// (`lib.rs`) holds all but two: `/` is dispatched separately by
/// `scan_slash_or_comment` (it must first rule out the three comment forms) and
/// `_` by `scan_underscore_or_ident` (a lone `_` is the wildcard token, a longer
/// run is an identifier). A reader that saw only the match would silently let
/// the grammar drop both, so both are named here rather than derived — the
/// scattering is `plan_grammar.md`'s open debt #48, and Stage 2 is what
/// collapses it.
pub fn lexer_glyphs() -> BTreeSet<String> {
    let src = lexer_src("lib.rs");
    let at = src
        .find("fn scan_punct_or_error")
        .expect("`scan_punct_or_error` in the lexer");
    let end = src[at..]
        .find("=> return self.scan_unknown_byte()")
        .expect("the fallthrough arm of `scan_punct_or_error`")
        + at;
    let mut out: BTreeSet<String> = ["/", "_"].into_iter().map(str::to_owned).collect();
    // One arm per line: `(b'x', Some(b'y')) => (SyntaxKind::…, 2),`, with the
    // three-byte forms carrying their third byte in a `if peek2 == Some(b'=')`
    // guard. The glyph is the arm PATTERN's byte literals in order, so guard and
    // tuple read the same way.
    for line in src[at..end].lines() {
        let Some(head) = line.trim_start().strip_prefix('(') else {
            continue;
        };
        let Some(pattern_end) = head.find("=>") else {
            continue;
        };
        let glyph = byte_chars(&head[..pattern_end]);
        if !glyph.is_empty() {
            out.insert(glyph);
        }
    }
    assert!(out.len() > 20, "the lexer glyph table did not read");
    out
}

/// The characters of every `b'x'` byte literal in `text`, in order.
fn byte_chars(text: &str) -> String {
    let mut out = String::new();
    let mut at = 0usize;
    while let Some(found) = text[at..].find("b'") {
        let start = at + found + 2;
        let ch = text[start..].chars().next().unwrap_or(' ');
        at = start + ch.len_utf8() + 1;
        out.push(ch);
    }
    out
}

/// **The lexer's identifier character set** — the `matches!` arms of
/// `is_ident_continue` (`ck_lex/src/lib.rs`), as inclusive `(lo, hi)` ranges.
///
/// This is the IST the `ident` TERMINAL reconciles against: `Grammar.ckx`
/// declares that terminal as a composition of `LiteralDSL.ck`'s closed classes
/// plus a named residue, and the gate proves the two describe the same set of
/// characters. An identifier rule that lived only in Rust would be exactly the
/// content/mechanism inversion this plan exists to close.
pub fn lexer_ident_chars() -> BTreeSet<(char, char)> {
    let src = lexer_src("lib.rs");
    let at = src
        .find("const fn is_ident_continue")
        .expect("`is_ident_continue` in the lexer");
    let open = src[at..].find("matches!(").expect("its `matches!` arms") + at;
    let close = src[open..].find(')').expect("the end of the arms") + open;
    let mut out = BTreeSet::new();
    for arm in src[open..close].split('|') {
        let bytes = byte_chars(arm);
        let mut chars = bytes.chars();
        match (chars.next(), chars.next()) {
            (Some(lo), Some(hi)) => {
                out.insert((lo, hi));
            }
            (Some(only), None) => {
                out.insert((only, only));
            }
            _ => {}
        }
    }
    assert!(!out.is_empty(), "the lexer identifier rule did not read");
    out
}

/// **The operator glyphs `Operators.ck` declares** — the CONTENT half of the
/// glyph vocabulary (`docs/operators.md`: "every operator symbol is DECLARED
/// here … The compiler holds NO built-in `+`").
///
/// The grammar does not re-declare them: a glyph is accounted for by the
/// content unit that owns it, and the completeness gate compares the UNION
/// against the lexer.
pub fn operator_glyphs() -> BTreeSet<String> {
    let src = fs::read_to_string(repo_root().join("tests/corpus/stdlib/Operators.ck"))
        .expect("read Operators.ck");
    let mut out = BTreeSet::new();
    for line in strip_comments(&src).lines() {
        let Some(rest) = line.trim_start().strip_prefix("operator ") else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let _fixity = words.next();
        if let Some(glyph) = words.next()
            && !glyph.is_empty()
            && !glyph.starts_with('{')
        {
            out.insert(glyph.to_owned());
        }
    }
    assert!(!out.is_empty(), "no operator glyphs read from Operators.ck");
    out
}

/// **The lexer's LITERAL token kinds** — every `…Lit` variant of `ck_lex`'s
/// `SyntaxKind`.
///
/// These are the letters of the grammar's alphabet that carry a payload, and
/// `Grammar.ckx`'s `data TokenClass` is meant to be exactly their content-side
/// mirror. A kind the lexer emits with no class is a token the grammar cannot
/// name — the file could not tokenize its own backtick source while `PatternLit`
/// was missing, which is as sharp as an incompleteness gets.
pub fn lexer_literal_kinds() -> BTreeSet<String> {
    let src = lexer_src("syntax_kind.rs");
    let at = src.find("pub enum SyntaxKind").expect("`enum SyntaxKind`");
    let mut out = BTreeSet::new();
    for line in src[at..].lines() {
        let name = line.trim().trim_end_matches(',');
        if name.ends_with("Lit")
            && name.chars().all(|c| c.is_ascii_alphanumeric())
            && name.starts_with(char::is_uppercase)
        {
            out.insert(name.to_owned());
        }
    }
    assert!(!out.is_empty(), "no `…Lit` kinds read from the lexer");
    out
}

/// The longest keyword spelling in the lexer's vocabulary — the width a
/// `GForm::Tok` must be able to hold.
pub fn longest_keyword() -> usize {
    lexer_keywords()
        .iter()
        .map(String::len)
        .max()
        .expect("a non-empty keyword table")
}
