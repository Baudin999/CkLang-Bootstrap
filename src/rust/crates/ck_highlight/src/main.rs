#![forbid(unsafe_code)]

//! `ck-highlight` — a tiny, dependency-light syntax-highlighting helper.
//!
//! Reads `CkLang` source from stdin, runs the real [`ck_lex`] lexer, and
//! writes one highlight span per line to stdout in the format:
//!
//! ```text
//! <start> <len> <class>
//! ```
//!
//! `<start>` and `<len>` are byte offsets into the input; `<class>` is one
//! of a small, stable set of highlight classes (see [`class_of`]). The
//! stream covers every byte of the input contiguously — whitespace and
//! newlines are emitted as the `text` class — so a consumer can rebuild
//! fully-coloured lines without any gap-filling logic. The only token not
//! emitted is the zero-width `Eof` (and any other zero-width token).
//!
//! This is the bootstrap `CkEditor`'s highlighter for `.ck` / `.ckh` /
//! `.cktest` files: the editor spawns it once per buffer change, pipes the
//! buffer to stdin, and maps each class to a theme colour. It deliberately
//! does *not* parse, resolve, or type-check — it is just the lexer, so it
//! stays small and starts fast. The class set below is the contract
//! between this binary and any consumer; treat changes to it as a contract
//! change (see `scripts/ckeditor-integration.sh`).

use std::io::{self, Read, Write};

use ck_lex::{SyntaxKind, lex};
use ck_span::FileId;

fn main() -> io::Result<()> {
    let mut src = String::new();
    io::stdin().read_to_string(&mut src)?;

    let rendered = render(&src);

    let stdout = io::stdout();
    let mut handle = stdout.lock();
    handle.write_all(rendered.as_bytes())?;
    handle.flush()
}

/// Lex `src` and render the highlight-span stream described in the crate
/// docs. Pure: takes the source, returns the full stdout payload.
#[must_use]
fn render(src: &str) -> String {
    use std::fmt::Write as _;

    let lexed = lex(FileId(0), src);
    let mut buf = String::new();
    for token in &lexed.tokens {
        let start = token.span.start.to_usize();
        let len = token.span.end.to_usize().saturating_sub(start);
        if len == 0 {
            // Eof (and any other zero-width token) has nothing to colour:
            // a consumer that rebuilds lines from byte ranges would emit an
            // empty span. Skip it.
            continue;
        }
        let _ = writeln!(buf, "{start} {len} {}", class_of(token.kind));
    }
    buf
}

/// Map a lexer [`SyntaxKind`] to its highlight class. The returned string
/// is part of the stdout contract — a consumer matches on it to choose a
/// colour. Only kinds the lexer can emit are classified explicitly;
/// whitespace, newlines, and the parser-only node kinds (never produced
/// here) all render as the uncoloured `text` class.
//
// `match_same_arms` is allowed deliberately: the explicit `Whitespace |
// Newline` arm documents that trivia is intentionally uncoloured, even
// though its body matches the parser-node catch-all. Folding them into one
// arm would hide that intent behind a wildcard.
#[allow(clippy::match_same_arms)]
fn class_of(kind: SyntaxKind) -> &'static str {
    use SyntaxKind::{
        Actor, And, Arrow, BangEq, BlockComment, CharLit, Colon, Colon2, Comma, Composes, Const,
        Data, Defer, Despawn, DocComment, Dot, DotDot, DotDotEq, Effect, Else, Eq, EqEq, Error,
        FalseKw, FatArrow, FloatLit, Fn, For, Http, Ident, If, Impl, In, IntLit, Is, IsNot, LAngle,
        LAngleEq, LBrace, LBracket, LParen, Let, LineComment, Match, Minus, Mod, Mut, Newline, Not,
        Or, Percent, Plus, ProseBlock, Provides, RAngle, RAngleEq, RBrace, RBracket, RParen, Rec,
        Receive, Record, Return, Semicolon, Slash, Spawn, Star, State, StringLit, Test, Trait,
        Trap, TrueKw, Underscore, When, Where, While, Whitespace, With,
    };
    match kind {
        // Reserved keywords and the boolean-operator keywords (`and`, `or`,
        // `not`, `is`, `is not`).
        And | Or | Not | Is | IsNot | Actor | Trap | Composes | Const | Data | Defer | Despawn
        | Effect | Else | Fn | For | Http | If | Impl | In | Let | Match | Mod | Mut | Provides
        | Receive | Record | Rec | Return | Spawn | State | Test | Trait | Where | When | While
        | With => "keyword",
        // Boolean literals get their own class so a theme can tint them
        // like constants rather than like keywords.
        TrueKw | FalseKw => "boolean",
        Ident => "ident",
        IntLit | FloatLit => "number",
        StringLit => "string",
        CharLit => "char",
        LineComment | BlockComment => "comment",
        DocComment | ProseBlock => "doc",
        Eq | EqEq | BangEq | LAngle | RAngle | LAngleEq | RAngleEq | Plus | Minus | Star
        | Slash | Percent | Arrow | FatArrow | DotDot | DotDotEq => "operator",
        Colon2 | Dot | LBracket | RBracket | LParen | RParen | LBrace | RBrace | Comma
        | Semicolon | Colon | Underscore => "punct",
        Whitespace | Newline => "text",
        Error => "error",
        // Parser node kinds are never emitted by the lexer; nothing to
        // colour.
        _ => "text",
    }
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn empty_input_emits_nothing() {
        assert_eq!(render(""), "");
    }

    #[test]
    fn covers_keyword_ident_op_number_and_punct() {
        // `let x = 1;` exercises a keyword, whitespace, an ident, an
        // operator, a number literal, and a punctuation token — and proves
        // the byte offsets are contiguous and cover the whole input.
        let got = render("let x = 1;");
        let want = "\
0 3 keyword
3 1 text
4 1 ident
5 1 text
6 1 operator
7 1 text
8 1 number
9 1 punct
";
        assert_eq!(got, want);
    }

    #[test]
    fn classifies_strings_comments_and_booleans() {
        let got = render("\"hi\" // note\ntrue");
        let want = "\
0 4 string
4 1 text
5 7 comment
12 1 text
13 4 boolean
";
        assert_eq!(got, want);
    }

    #[test]
    fn doc_comment_is_distinct_from_line_comment() {
        let got = render("/// doc");
        assert_eq!(got, "0 7 doc\n");
    }

    #[test]
    fn unrecognized_byte_is_an_error_span() {
        // `@` is outside the implemented lexer scope → an Error token.
        let got = render("@");
        assert_eq!(got, "0 1 error\n");
    }
}
