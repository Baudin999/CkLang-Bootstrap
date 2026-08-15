mod Token

// The token vocabulary of CkLang. Source of the spellings: Grammar.ckx
// §3.1 (the vocabulary is the productions' quoted spellings). Until a
// machine gate reconciles this list against Grammar.ckx in both
// directions, this file claims nothing beyond what its tests exercise.

// A span is byte offsets into the source of one module file — the lexer
// never copies text; every downstream reader slices the source by span.
record Span { start: Int, end: Int }

data TokenKind {
   // ── token classes (Grammar.ckx TokenClass) ──
   Ident,
   IntLit,
   FloatLit,
   StrLit,
   CharLit,
   PatternLit,
   Glyph,          // ONE operator-glyph token; membership is Operators.ck's

   // ── keywords — every quoted alpha spelling a production mentions ──
   KwMod,          // 'mod'
   KwProvides,     // 'provides'
   KwOr,           // 'or'      — the one type-position word operator
   KwFn,           // 'fn'
   KwFnTy,         // 'Fn'      — the fn-type head
   KwRecord,       // 'record'
   KwComposes,     // 'composes'
   KwData,         // 'data'
   KwNewtype,      // 'newtype'
   KwType,         // 'type'
   KwConst,        // 'const'
   KwRec,          // 'rec'
   KwEffect,       // 'effect'
   KwWhere,        // 'where'
   KwIs,           // 'is'
   KwAnd,          // 'and'
   KwNot,          // 'not'
   KwIntrinsic,    // 'intrinsic'
   KwTrait,        // 'trait'
   KwImpl,         // 'impl'
   KwActor,        // 'actor'
   KwReceive,      // 'receive'
   KwConcurrency,  // 'concurrency'
   KwTest,         // 'test'
   KwSeed,         // 'seed'
   KwState,        // 'state'
   KwOperator,     // 'operator'
   KwLet,          // 'let'
   KwMut,          // 'mut'
   KwDefer,        // 'defer'
   KwReturn,       // 'return'
   KwTrap,         // 'trap'
   KwWhile,        // 'while'
   KwFor,          // 'for'
   KwIn,           // 'in'
   KwIf,           // 'if'
   KwElse,         // 'else'
   KwMatch,        // 'match'
   KwWhen,         // 'when'
   KwTrue,         // 'true'
   KwFalse,        // 'false'
   KwWith,         // 'with'

   // ── punctuation — every quoted symbol spelling a production mentions ──
   LBrace,         // '{'
   RBrace,         // '}'
   LParen,         // '('
   RParen,         // ')'
   LBracket,       // '['
   RBracket,       // ']'
   LPipeParen,     // '(|'
   RPipeParen,     // '|)'
   Lt,             // '<'
   Gt,             // '>'
   ColonColon,     // '::'
   Colon,          // ':'
   Semi,           // ';'
   Comma,          // ','
   Dot,            // '.'
   DotDot,         // '..'
   DotDotEq,       // '..='
   Arrow,          // '->'
   FatArrow,       // '=>'
   Eq,             // '='
   Underscore,     // '_'

   // ── structure ──
   Eof,
   Error,
}

record Token { kind: TokenKind, span: Span }

// ── span/text helpers — every downstream reader slices source by span ─────

fn word_len(t: Token) -> Int = t.span.end - t.span.start

// The sub-region of `src` covering bytes s..e — the one way a span becomes
// readable text.
fn span_region(src: Region, s: Int, e: Int) -> Region =
   Region { offset: src.offset + s::usize, size: (e - s)::usize }

fn word_region(src: Region, t: Token) -> Region =
   span_region(src, t.span.start, t.span.end)

// Two spans of `src` spell the same bytes.
fn span_eq(src: Region, a_s: Int, a_e: Int, b_s: Int, b_e: Int) -> Bool {
   (a_e - a_s) == (b_e - b_s)
      && Bytes::byte_eq(span_region(src, a_s, a_e), span_region(src, b_s, b_e), a_e - a_s)
}

// Token `t` spells exactly the word `w`.
fn word_is(src: Region, t: Token, w: String) -> Bool {
   word_len(t) == Bytes::str_len(w)
      && Bytes::byte_eq(word_region(src, t), Bytes::of_str(w), Bytes::str_len(w))
}

// ── tests — the machine's word (Law 3) ────────────────────────────────────

test fn a_span_reads_back_its_own_bytes() -> Unit {
   let src = Bytes::of_str("const A"::String);
   let t = Token { kind: TokenKind::Ident, span: Span { start: 6, end: 7 } };
   Assert::check(word_len(t) == 1, "the span's length is its byte count");
   Assert::check(word_is(src, t, "A"::String), "the span spells its bytes");
   Assert::check(!word_is(src, t, "B"::String), "a different word does not match");
}

test fn span_equality_is_spelling_equality() -> Unit {
   let src = Bytes::of_str("ab ab ac"::String);
   Assert::check(span_eq(src, 0, 2, 3, 5), "two spans of the same spelling are equal");
   Assert::check(!span_eq(src, 0, 2, 6, 8), "a different spelling is not equal");
   Assert::check(!span_eq(src, 0, 2, 3, 4), "a different length is not equal");
}
