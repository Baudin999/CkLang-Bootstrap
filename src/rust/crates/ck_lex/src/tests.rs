//! Unit tests for the lexer. Kept in a sibling module so production
//! `lib.rs` stays browsable (architectural rule R3 caps it at 1000 lines).

use super::*;

fn kinds(src: &str) -> Vec<SyntaxKind> {
    lex(FileId(0), src).tokens.iter().map(|t| t.kind).collect()
}

fn spans(src: &str) -> Vec<(u32, u32)> {
    lex(FileId(0), src)
        .tokens
        .iter()
        .map(|t| (t.span.start.0, t.span.end.0))
        .collect()
}

#[test]
fn empty_input_just_eof() {
    assert_eq!(kinds(""), vec![SyntaxKind::Eof]);
}

#[test]
fn ascii_identifier() {
    assert_eq!(kinds("foo"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
}

#[test]
fn ident_with_digits_and_underscores() {
    assert_eq!(
        kinds("hello_world_42"),
        vec![SyntaxKind::Ident, SyntaxKind::Eof]
    );
}

#[test]
fn underscore_alone_is_wildcard() {
    assert_eq!(kinds("_"), vec![SyntaxKind::Underscore, SyntaxKind::Eof]);
}

#[test]
fn underscore_prefix_is_ident_not_wildcard() {
    assert_eq!(kinds("_x"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
}

#[test]
fn decimal_integer() {
    assert_eq!(kinds("42"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
}

#[test]
fn long_decimal() {
    assert_eq!(kinds("1000000"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
}

#[test]
fn horizontal_whitespace_runs_together() {
    assert_eq!(
        kinds("  \t  "),
        vec![SyntaxKind::Whitespace, SyntaxKind::Eof]
    );
}

#[test]
fn newline_lf_is_one_token() {
    assert_eq!(kinds("\n"), vec![SyntaxKind::Newline, SyntaxKind::Eof]);
}

#[test]
fn newline_crlf_is_one_token() {
    assert_eq!(kinds("\r\n"), vec![SyntaxKind::Newline, SyntaxKind::Eof]);
}

#[test]
fn punctuation_basics() {
    assert_eq!(
        kinds("(){}[],;:"),
        vec![
            SyntaxKind::LParen,
            SyntaxKind::RParen,
            SyntaxKind::LBrace,
            SyntaxKind::RBrace,
            SyntaxKind::LBracket,
            SyntaxKind::RBracket,
            SyntaxKind::Comma,
            SyntaxKind::Semicolon,
            SyntaxKind::Colon,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn double_colon_vs_colon() {
    assert_eq!(kinds("::"), vec![SyntaxKind::Colon2, SyntaxKind::Eof]);
    assert_eq!(kinds(":"), vec![SyntaxKind::Colon, SyntaxKind::Eof]);
}

#[test]
fn dot_and_dotdot() {
    assert_eq!(kinds(".."), vec![SyntaxKind::DotDot, SyntaxKind::Eof]);
    assert_eq!(kinds("."), vec![SyntaxKind::Dot, SyntaxKind::Eof]);
}

#[test]
fn dotdoteq_is_three_byte_punct() {
    // Slice 23: inclusive-range operator `..=` lexes as a single token
    // via maximal munch — the existing `..` arm has to give way to the
    // longer match.
    assert_eq!(kinds("..="), vec![SyntaxKind::DotDotEq, SyntaxKind::Eof]);
}

#[test]
fn dotdoteq_after_int_is_inclusive_range() {
    // `0..=10` lexes as `IntLit DotDotEq IntLit`, mirroring how `0..10`
    // lexes as `IntLit DotDot IntLit` (see `dotdot_after_int_is_range`).
    assert_eq!(
        kinds("0..=10"),
        vec![
            SyntaxKind::IntLit,
            SyntaxKind::DotDotEq,
            SyntaxKind::IntLit,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn dotdot_then_eq_separated_stays_two_tokens() {
    // `.. =` (a space between `..` and `=`) must lex as `DotDot Eq`,
    // not `DotDotEq`. The three-byte arm only fires when the bytes are
    // adjacent.
    assert_eq!(
        kinds(".. ="),
        vec![
            SyntaxKind::DotDot,
            SyntaxKind::Whitespace,
            SyntaxKind::Eq,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn eq_eqeq_fatarrow() {
    assert_eq!(kinds("="), vec![SyntaxKind::Eq, SyntaxKind::Eof]);
    assert_eq!(kinds("=="), vec![SyntaxKind::EqEq, SyntaxKind::Eof]);
    assert_eq!(kinds("=>"), vec![SyntaxKind::FatArrow, SyntaxKind::Eof]);
}

#[test]
fn arrow_vs_minus() {
    assert_eq!(kinds("->"), vec![SyntaxKind::Arrow, SyntaxKind::Eof]);
    assert_eq!(kinds("-"), vec![SyntaxKind::Minus, SyntaxKind::Eof]);
}

#[test]
fn comparators() {
    assert_eq!(kinds("<"), vec![SyntaxKind::LAngle, SyntaxKind::Eof]);
    assert_eq!(kinds("<="), vec![SyntaxKind::LAngleEq, SyntaxKind::Eof]);
    assert_eq!(kinds(">"), vec![SyntaxKind::RAngle, SyntaxKind::Eof]);
    assert_eq!(kinds(">="), vec![SyntaxKind::RAngleEq, SyntaxKind::Eof]);
    assert_eq!(kinds("!="), vec![SyntaxKind::BangEq, SyntaxKind::Eof]);
}

#[test]
fn value_logical_operators() {
    // B6a: value-logical `&&` / `||` / `!` (SYMBOLS). Maximal munch keeps `!=`
    // a `BangEq` while a lone `!` is the new `Bang`.
    assert_eq!(kinds("&&"), vec![SyntaxKind::AmpAmp, SyntaxKind::Eof]);
    assert_eq!(kinds("||"), vec![SyntaxKind::PipePipe, SyntaxKind::Eof]);
    assert_eq!(kinds("!"), vec![SyntaxKind::Bang, SyntaxKind::Eof]);
    assert_eq!(
        kinds("!a"),
        vec![SyntaxKind::Bang, SyntaxKind::Ident, SyntaxKind::Eof]
    );
    // `!=` stays one token (maximal munch), not `Bang` `Eq`.
    assert_eq!(kinds("!="), vec![SyntaxKind::BangEq, SyntaxKind::Eof]);
}

#[test]
fn bare_bitwise_glyphs_lex_as_tokens() {
    // The bitwise glyphs `& | ^ ~` and the compound `++ << >>` lex as single
    // tokens (operators B1) — maximal munch keeps `&&`/`||`/`|)`/`(|` intact.
    // The lexer attaches no operator meaning; `Operators.ck` owns fixity and
    // precedence.
    assert_eq!(kinds("&"), vec![SyntaxKind::Amp, SyntaxKind::Eof]);
    assert_eq!(kinds("|"), vec![SyntaxKind::Pipe, SyntaxKind::Eof]);
    assert_eq!(kinds("^"), vec![SyntaxKind::Caret, SyntaxKind::Eof]);
    assert_eq!(kinds("~"), vec![SyntaxKind::Tilde, SyntaxKind::Eof]);
    assert_eq!(kinds("++"), vec![SyntaxKind::PlusPlus, SyntaxKind::Eof]);
    assert_eq!(kinds("<<"), vec![SyntaxKind::LAngleAngle, SyntaxKind::Eof]);
    assert_eq!(kinds(">>"), vec![SyntaxKind::RAngleAngle, SyntaxKind::Eof]);
    // Maximal munch: the doubled/paired forms still win over the bare glyph.
    assert_eq!(kinds("&&"), vec![SyntaxKind::AmpAmp, SyntaxKind::Eof]);
    assert_eq!(kinds("||"), vec![SyntaxKind::PipePipe, SyntaxKind::Eof]);
    // The named-tuple delimiters are unchanged by the bare-`|` glyph.
    assert_eq!(kinds("(|"), vec![SyntaxKind::LParenPipe, SyntaxKind::Eof]);
    assert_eq!(kinds("|)"), vec![SyntaxKind::PipeRParen, SyntaxKind::Eof]);
}

#[test]
fn arithmetic_operators() {
    assert_eq!(
        kinds("+-*/%"),
        vec![
            SyntaxKind::Plus,
            SyntaxKind::Minus,
            SyntaxKind::Star,
            SyntaxKind::Slash,
            SyntaxKind::Percent,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn unknown_byte_produces_error_token_and_diagnostic() {
    let out = lex(FileId(0), "@");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.tokens[1].kind, SyntaxKind::Eof);
    assert_eq!(out.tokens[0].span.start, BytePos(0));
    assert_eq!(out.tokens[0].span.end, BytePos(1));
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0001");
}

#[test]
fn unknown_byte_does_not_halt_lexer() {
    assert_eq!(
        kinds("foo @ bar"),
        vec![
            SyntaxKind::Ident,
            SyntaxKind::Whitespace,
            SyntaxKind::Error,
            SyntaxKind::Whitespace,
            SyntaxKind::Ident,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn spans_are_byte_offsets() {
    assert_eq!(spans("ab cd"), vec![(0, 2), (2, 3), (3, 5), (5, 5)]);
}

#[test]
fn multibyte_non_ascii_advances_one_codepoint() {
    let out = lex(FileId(0), "é");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.tokens[0].span.end.0, 2);
    assert_eq!(out.tokens[1].kind, SyntaxKind::Eof);
    assert_eq!(out.diagnostics.len(), 1);
}

#[test]
fn eof_span_is_empty_at_end() {
    let out = lex(FileId(0), "abc");
    let eof = out.tokens.last().copied().expect("at least one token");
    assert_eq!(eof.kind, SyntaxKind::Eof);
    assert!(eof.span.is_empty());
    assert_eq!(eof.span.start, BytePos(3));
}

#[test]
fn render_tokens_basic_shapes() {
    let src = "foo + 42";
    let out = lex(FileId(0), src);
    let rendered = render_tokens(&out, src);
    assert_eq!(
        rendered,
        concat!(
            "  [0..3]   Ident         \"foo\"\n",
            "  [3..4]   Whitespace    \" \"\n",
            "  [4..5]   Plus          \"+\"\n",
            "  [5..6]   Whitespace    \" \"\n",
            "  [6..8]   IntLit        \"42\"\n",
            "  [8..8]   Eof\n",
        )
    );
}

#[test]
fn render_tokens_escapes_newlines() {
    let src = "x\n";
    let out = lex(FileId(0), src);
    let rendered = render_tokens(&out, src);
    assert_eq!(
        rendered,
        concat!(
            "  [0..1]   Ident         \"x\"\n",
            "  [1..2]   Newline       \"\\n\"\n",
            "  [2..2]   Eof\n",
        )
    );
}

#[test]
fn render_tokens_includes_error_token_text() {
    let src = "@";
    let out = lex(FileId(0), src);
    let rendered = render_tokens(&out, src);
    assert_eq!(
        rendered,
        concat!("  [0..1]   Error         \"@\"\n", "  [1..1]   Eof\n",)
    );
}

#[test]
fn render_tokens_empty_input_is_just_eof() {
    let out = lex(FileId(0), "");
    let rendered = render_tokens(&out, "");
    assert_eq!(rendered, "  [0..0]   Eof\n");
}

// -- Slice 2 --

fn diags(src: &str) -> Vec<&'static str> {
    lex(FileId(0), src)
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn line_comment_runs_to_eol() {
    assert_eq!(
        kinds("// hi\nx"),
        vec![
            SyntaxKind::LineComment,
            SyntaxKind::Newline,
            SyntaxKind::Ident,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn doc_comment_is_distinct_from_line_comment() {
    assert_eq!(
        kinds("/// doc\n"),
        vec![SyntaxKind::DocComment, SyntaxKind::Newline, SyntaxKind::Eof]
    );
}

#[test]
fn quad_slash_is_line_comment_not_doc() {
    assert_eq!(
        kinds("//// banner\n"),
        vec![
            SyntaxKind::LineComment,
            SyntaxKind::Newline,
            SyntaxKind::Eof
        ]
    );
}

#[test]
fn lone_slash_is_operator() {
    assert_eq!(
        kinds("a / b"),
        vec![
            SyntaxKind::Ident,
            SyntaxKind::Whitespace,
            SyntaxKind::Slash,
            SyntaxKind::Whitespace,
            SyntaxKind::Ident,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn block_comment_single_line() {
    assert_eq!(
        kinds("/* hi */ x"),
        vec![
            SyntaxKind::BlockComment,
            SyntaxKind::Whitespace,
            SyntaxKind::Ident,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn block_comment_multi_line() {
    let src = "/* a\nb\nc */";
    assert_eq!(kinds(src), vec![SyntaxKind::BlockComment, SyntaxKind::Eof]);
}

#[test]
fn unterminated_block_comment_diagnoses_e0002() {
    let src = "/* never closed";
    let out = lex(FileId(0), src);
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0002");
}

#[test]
fn keyword_table_basics() {
    assert_eq!(kinds("fn"), vec![SyntaxKind::Fn, SyntaxKind::Eof]);
    assert_eq!(kinds("actor"), vec![SyntaxKind::Actor, SyntaxKind::Eof]);
    assert_eq!(kinds("let"), vec![SyntaxKind::Let, SyntaxKind::Eof]);
    assert_eq!(kinds("for"), vec![SyntaxKind::For, SyntaxKind::Eof]);
    assert_eq!(kinds("if"), vec![SyntaxKind::If, SyntaxKind::Eof]);
    assert_eq!(kinds("else"), vec![SyntaxKind::Else, SyntaxKind::Eof]);
    assert_eq!(kinds("while"), vec![SyntaxKind::While, SyntaxKind::Eof]);
    assert_eq!(kinds("in"), vec![SyntaxKind::In, SyntaxKind::Eof]);
    assert_eq!(kinds("type"), vec![SyntaxKind::Type, SyntaxKind::Eof]);
    assert_eq!(kinds("newtype"), vec![SyntaxKind::Newtype, SyntaxKind::Eof]);
    assert_eq!(
        kinds("is"),
        vec![SyntaxKind::Is, SyntaxKind::Eof],
        "is is a single keyword; `is not` is parser-side"
    );
    assert_eq!(
        kinds("is not"),
        vec![
            SyntaxKind::Is,
            SyntaxKind::Whitespace,
            SyntaxKind::Not,
            SyntaxKind::Eof,
        ],
        "`is not` is two tokens at the lex level"
    );
}

#[test]
fn keyword_prefix_is_still_ident() {
    // `fnord` starts with `fn` but is one Ident, not Fn + ord.
    assert_eq!(kinds("fnord"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
    assert_eq!(kinds("truely"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
}

#[test]
fn underscore_prefixed_keyword_is_ident() {
    assert_eq!(kinds("_fn"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
}

#[test]
fn float_literal() {
    assert_eq!(kinds("3.14"), vec![SyntaxKind::FloatLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0.0"), vec![SyntaxKind::FloatLit, SyntaxKind::Eof]);
}

#[test]
fn trailing_dot_is_int_then_dot() {
    assert_eq!(
        kinds("42."),
        vec![SyntaxKind::IntLit, SyntaxKind::Dot, SyntaxKind::Eof]
    );
}

#[test]
fn dotdot_after_int_is_range() {
    // `0..10` is the half-open range from the syntax docs.
    assert_eq!(
        kinds("0..10"),
        vec![
            SyntaxKind::IntLit,
            SyntaxKind::DotDot,
            SyntaxKind::IntLit,
            SyntaxKind::Eof,
        ]
    );
}

// -- Slice 4: number literal extensions (hex/bin/oct + underscores) --

#[test]
fn hex_literal_basics() {
    assert_eq!(kinds("0x1F"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0xff"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0xFF"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0xCAFE"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0x0"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
}

#[test]
fn binary_literal_basics() {
    assert_eq!(kinds("0b0"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0b1010"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(
        kinds("0b11111111"),
        vec![SyntaxKind::IntLit, SyntaxKind::Eof]
    );
}

#[test]
fn octal_literal_basics() {
    assert_eq!(kinds("0o0"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0o755"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(kinds("0o17"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
}

#[test]
fn decimal_underscore_separators() {
    assert_eq!(kinds("1_000"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    assert_eq!(
        kinds("1_000_000"),
        vec![SyntaxKind::IntLit, SyntaxKind::Eof]
    );
    // float fractional part may also carry separators
    assert_eq!(
        kinds("3.141_592"),
        vec![SyntaxKind::FloatLit, SyntaxKind::Eof]
    );
    assert_eq!(
        kinds("12_345.678_901"),
        vec![SyntaxKind::FloatLit, SyntaxKind::Eof]
    );
}

#[test]
fn hex_underscore_separators() {
    assert_eq!(
        kinds("0xCAFE_BABE"),
        vec![SyntaxKind::IntLit, SyntaxKind::Eof]
    );
    assert_eq!(
        kinds("0b1111_0000"),
        vec![SyntaxKind::IntLit, SyntaxKind::Eof]
    );
    assert_eq!(kinds("0o17_55"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
}

#[test]
fn empty_hex_body_diagnoses_e0011() {
    let out = lex(FileId(0), "0x");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.tokens[0].span.start, BytePos(0));
    assert_eq!(out.tokens[0].span.end, BytePos(2));
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0011");
}

#[test]
fn invalid_hex_digit_diagnoses_e0011() {
    // `G` is not a hex digit but is ident-continue; the whole bad run
    // folds into one Error token.
    let out = lex(FileId(0), "0xFG");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.tokens[0].span.end, BytePos(4));
    assert_eq!(out.diagnostics[0].code, "E0011");
}

#[test]
fn underscore_immediately_after_prefix_is_e0011() {
    let out = lex(FileId(0), "0x_FF");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0011");
}

#[test]
fn double_underscore_in_int_is_e0011() {
    let out = lex(FileId(0), "1__0");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.tokens[0].span.end, BytePos(4));
    assert_eq!(out.diagnostics[0].code, "E0011");
}

#[test]
fn trailing_underscore_in_int_is_e0011() {
    let out = lex(FileId(0), "1_");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0011");
}

#[test]
fn trailing_underscore_in_float_fraction_is_e0011() {
    let out = lex(FileId(0), "1.5_");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0011");
}

#[test]
fn type_suffix_is_extended_numeric_error() {
    assert_eq!(diags("42u32"), vec!["E0008"]);
}

#[test]
fn exponent_form_is_extended_numeric_error() {
    assert_eq!(diags("1e10"), vec!["E0008"]);
}

#[test]
fn uppercase_prefix_is_extended_numeric_error() {
    // `0X1F` is not recognized as a hex prefix; the `0` is an `IntLit`
    // and the trailing `X1F` triggers the suffix path → E0008.
    assert_eq!(diags("0X1F"), vec!["E0008"]);
    assert_eq!(diags("0B10"), vec!["E0008"]);
}

#[test]
fn leading_underscore_before_digit_is_ident_not_numeric() {
    // `_1` enters the underscore-or-ident scanner; it is one Ident.
    assert_eq!(kinds("_1"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
}

#[test]
fn dot_in_hex_does_not_form_a_float() {
    // `0xFF.5` lexes as IntLit Dot IntLit — there is no hex-float
    // in v0; the `.` is just a Dot punctuator.
    assert_eq!(
        kinds("0xFF.5"),
        vec![
            SyntaxKind::IntLit,
            SyntaxKind::Dot,
            SyntaxKind::IntLit,
            SyntaxKind::Eof,
        ]
    );
}

#[test]
fn hex_then_dotdot_then_hex() {
    // `0xFF..0xAA` is the half-open range with hex bounds.
    assert_eq!(
        kinds("0xFF..0xAA"),
        vec![
            SyntaxKind::IntLit,
            SyntaxKind::DotDot,
            SyntaxKind::IntLit,
            SyntaxKind::Eof,
        ]
    );
}

// -- Slice 4: explicit literal-contract tests --
// `EmptyString` vs `String` is a type-level split (types.md). The lexer
// emits one `StringLit` either way; these tests pin that contract.

#[test]
fn empty_string_lexes_as_string_lit() {
    let out = lex(FileId(0), "\"\"");
    assert_eq!(
        out.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        vec![SyntaxKind::StringLit, SyntaxKind::Eof],
    );
    assert_eq!(out.tokens[0].span.start, BytePos(0));
    assert_eq!(out.tokens[0].span.end, BytePos(2));
    assert!(out.diagnostics.is_empty());
}

#[test]
fn non_empty_string_lexes_as_string_lit() {
    let out = lex(FileId(0), r#""hello""#);
    assert_eq!(out.tokens[0].kind, SyntaxKind::StringLit);
    assert!(out.diagnostics.is_empty());
}

#[test]
fn each_conservative_string_escape_individually() {
    for src in [
        r#""a\\b""#,
        r#""a\nb""#,
        r#""a\tb""#,
        r#""a\rb""#,
        r#""a\0b""#,
        r#""a\"b""#,
    ] {
        let out = lex(FileId(0), src);
        assert_eq!(
            out.tokens[0].kind,
            SyntaxKind::StringLit,
            "expected StringLit for {src}"
        );
        assert!(out.diagnostics.is_empty(), "unexpected diags for {src}");
    }
}

// -- Backtick pattern literals (`plan_literals` §3): one opaque `PatternLit`
// span (no escapes; the DSL inside is not lexed), unterminated → E0003.

#[test]
fn pattern_literal_lexes_opaquely_as_pattern_lit() {
    // Empty, a real pattern, and DSL bytes (`?` is otherwise unknown) → one raw `PatternLit`.
    for src in ["``", "`<rgb: hex{6}>`", "`'N' | 'S' <a: hex{2}>?`"] {
        let out = lex(FileId(0), src);
        assert_eq!(out.tokens[0].kind, SyntaxKind::PatternLit, "for {src}");
        assert!(out.diagnostics.is_empty(), "for {src}");
    }
}

#[test]
fn unterminated_pattern_literal_diagnoses_e0003() {
    // EOF or a raw newline before the close → Error + E0003; the file keeps tokenizing after.
    let eof = lex(FileId(0), "`abc");
    assert_eq!(eof.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(eof.diagnostics[0].code, "E0003");
    let nl = lex(FileId(0), "`abc\nx");
    assert_eq!(nl.diagnostics[0].code, "E0003");
    assert!(nl.tokens.iter().any(|t| t.kind == SyntaxKind::Ident));
}

#[test]
fn boolean_literals_have_dedicated_kinds() {
    // Booleans are NOT `Ident` — the lexer emits `TrueKw` / `FalseKw`.
    // The parser/type-checker treat these as boolean-literal expressions.
    assert_eq!(kinds("true"), vec![SyntaxKind::TrueKw, SyntaxKind::Eof]);
    assert_eq!(kinds("false"), vec![SyntaxKind::FalseKw, SyntaxKind::Eof]);
}

#[test]
fn boolean_prefixes_are_idents() {
    // `truely`, `truthy`, `falseness` all start with `true`/`false` but
    // are single identifiers, not Keyword + Ident.
    for src in ["truely", "truthy", "falseness", "falsework"] {
        assert_eq!(
            kinds(src),
            vec![SyntaxKind::Ident, SyntaxKind::Eof],
            "expected one Ident token for {src}"
        );
    }
}

#[test]
fn char_literal_with_multibyte_utf8_scalar() {
    // The lexer treats one UTF-8 codepoint as one character. `'é'`
    // (two bytes) is a single CharLit; the parser/type-checker can
    // later validate it's a valid Unicode scalar.
    let out = lex(FileId(0), "'é'");
    assert_eq!(out.tokens[0].kind, SyntaxKind::CharLit);
    assert_eq!(out.tokens[0].span.start, BytePos(0));
    // 1 byte for `'` + 2 bytes for `é` + 1 byte for `'` = 4 bytes
    assert_eq!(out.tokens[0].span.end, BytePos(4));
    assert!(out.diagnostics.is_empty());
}

#[test]
fn string_literal_basic() {
    assert_eq!(
        kinds("\"hello\""),
        vec![SyntaxKind::StringLit, SyntaxKind::Eof]
    );
    assert_eq!(kinds("\"\""), vec![SyntaxKind::StringLit, SyntaxKind::Eof]);
}

#[test]
fn string_escapes_recognised() {
    assert_eq!(
        kinds(r#""a\nb\t\\\0\r\"""#),
        vec![SyntaxKind::StringLit, SyntaxKind::Eof]
    );
}

#[test]
fn string_unrecognized_escape_is_error() {
    let out = lex(FileId(0), r#""a\q""#);
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0004");
}

#[test]
fn unterminated_string_at_eof() {
    let out = lex(FileId(0), "\"oops");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0003");
}

#[test]
fn unterminated_string_at_newline() {
    let out = lex(FileId(0), "\"oops\nrest");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0003");
    // recovery: newline and the next ident still tokenize
    let kinds: Vec<_> = out.tokens.iter().map(|t| t.kind).collect();
    assert!(kinds.contains(&SyntaxKind::Newline));
    assert!(kinds.contains(&SyntaxKind::Ident));
}

#[test]
fn char_literal_basic() {
    assert_eq!(kinds("'x'"), vec![SyntaxKind::CharLit, SyntaxKind::Eof]);
    assert_eq!(kinds(r"'\n'"), vec![SyntaxKind::CharLit, SyntaxKind::Eof]);
    assert_eq!(kinds(r"'\''"), vec![SyntaxKind::CharLit, SyntaxKind::Eof]);
}

#[test]
fn empty_char_literal_diagnoses_e0006() {
    let out = lex(FileId(0), "''");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0006");
}

#[test]
fn multi_char_literal_diagnoses_e0007() {
    let out = lex(FileId(0), "'ab'");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0007");
}

#[test]
fn unterminated_char_literal_at_eof() {
    let out = lex(FileId(0), "'x");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0005");
}

#[test]
fn char_unrecognized_escape_is_error() {
    let out = lex(FileId(0), r"'\q'");
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0004");
}

#[test]
fn char_double_quote_escape_is_unrecognized() {
    // `\"` is a string escape only; inside `'...'` it's an unrecognized
    // escape, mirroring how `\'` is unrecognized inside `"..."`.
    let out = lex(FileId(0), r#"'\"'"#);
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0004");
}

#[test]
fn string_single_quote_escape_is_unrecognized() {
    let out = lex(FileId(0), r#""\'""#);
    assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
    assert_eq!(out.diagnostics[0].code, "E0004");
}

#[test]
fn spans_after_slice2() {
    // Smoke-test that the new scanners produce contiguous spans.
    let src = "fn x = 3.14";
    assert_eq!(
        spans(src),
        vec![
            (0, 2),  // Fn
            (2, 3),  // ws
            (3, 4),  // x
            (4, 5),  // ws
            (5, 6),  // =
            (6, 7),  // ws
            (7, 11), // FloatLit
            (11, 11),
        ]
    );
}
