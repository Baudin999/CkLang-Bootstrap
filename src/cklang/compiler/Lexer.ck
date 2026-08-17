mod Lexer

// The lexer's envelope: the compiler declares its bounds (Law 1). A module
// file larger than MAX_SOURCE bytes (the one declaration is Lexer.ckh's),
// or one lexing to more than MAX_TOKENS tokens, refuses with an ordinary
// error — never a runtime discovery. Both are Lexer.ckh's declarations:
// every module that walks the stream bounds its walk by that one number.

// ── byte classification — single-return leaves ────────────────────────────

fn is_digit(b: u8) -> Bool {
   b >= 48::u8 && b <= 57::u8
}

fn is_alpha(b: u8) -> Bool {
   ((b >= 97::u8 && b <= 122::u8) || (b >= 65::u8 && b <= 90::u8)) || b == 95::u8
}

fn is_alnum(b: u8) -> Bool {
   is_digit(b) || is_alpha(b)
}

fn is_ws(b: u8) -> Bool {
   ((b == 32::u8 || b == 9::u8) || b == 13::u8) || b == 10::u8
}

// ── reading the source — spans over bytes, never copies ───────────────────

fn byte_at(src: Region, i: Int) -> u8 =
   Bytes::at(src, i)

// One byte of lookahead past a guard; 0 is "nothing there" (NUL is not in
// the surface alphabet, so the sentinel collides with no real byte).
fn peek(src: Region, len: Int, i: Int) -> u8 {
   if i < len { byte_at(src, i) } else { 0::u8 }
}

// The lexeme's own window — pure offset arithmetic over the source fence.
fn slice(src: Region, s: Int, e: Int) -> Region =
   Region { offset: src.offset + s::usize, size: (e - s)::usize }

fn mk(k: TokenKind, s: Int, e: Int) -> Token =
   Token { kind: k, span: Span { start: s, end: e } }

// ── trivia: whitespace and `//` comments ──────────────────────────────────

fn is_comment_open(src: Region, len: Int, i: Int) -> Bool {
   ((i + 1) < len && byte_at(src, i) == 47::u8) && byte_at(src, i + 1) == 47::u8
}

// Trivia is skipped by bounded recursion: the walk's state is the frame
// the compiler placed, never a memory-held cursor (owner, 2026-08-15).
// The depth bound is the source envelope — each step consumes at least
// one byte.

fn rec<65536> skip_line(src: Region, len: Int, i: Int) -> Int {
   if i < len && byte_at(src, i) != 10::u8 { skip_line(src, len, i + 1) } else { i }
}

fn rec<65536> skip_trivia(src: Region, len: Int, pos: Int) -> Int {
   if pos >= len { pos }
   else if is_ws(byte_at(src, pos)) { skip_trivia(src, len, pos + 1) }
   else if is_comment_open(src, len, pos) { skip_trivia(src, len, skip_line(src, len, pos + 2)) }
   else { pos }
}

// ── bounded scans — `rec<N>` where N is the terminal's declared width ─────
// (Grammar.ckx terminal layer: ident 128, int 24, float 32, str 256,
// pattern 512. The recursion bound IS the width law.)

fn rec<128> scan_ident_end(src: Region, len: Int, i: Int) -> Int {
   if i < len && is_alnum(byte_at(src, i)) { scan_ident_end(src, len, i + 1) } else { i }
}

fn rec<32> scan_digits_end(src: Region, len: Int, i: Int) -> Int {
   if i < len && is_digit(byte_at(src, i)) { scan_digits_end(src, len, i + 1) } else { i }
}

fn rec<256> scan_str_end(src: Region, len: Int, i: Int) -> Int {
   if i >= len { i }
   else if byte_at(src, i) == 34::u8 { i + 1 }
   else { scan_str_end(src, len, i + 1) }
}

fn rec<512> scan_pattern_end(src: Region, len: Int, i: Int) -> Int {
   if i >= len { i }
   else if byte_at(src, i) == 96::u8 { i + 1 }
   else { scan_pattern_end(src, len, i + 1) }
}

// ── keyword recognition — byte compare against the Grammar.ckx spellings ──

fn is_kw(src: Region, s: Int, e: Int, kw: String) -> Bool {
   (e - s) == Bytes::str_len(kw) && Bytes::byte_eq(slice(src, s, e), Bytes::of_str(kw), e - s)
}

// Grouped by spelling length so every `else if` chain stays inside the
// grammar's own `{0,16}` chain bound.

fn kw2(src: Region, s: Int, e: Int) -> TokenKind {
   if is_kw(src, s, e, "fn"::String) { TokenKind::KwFn }
   else if is_kw(src, s, e, "Fn"::String) { TokenKind::KwFnTy }
   else if is_kw(src, s, e, "or"::String) { TokenKind::KwOr }
   else if is_kw(src, s, e, "is"::String) { TokenKind::KwIs }
   else if is_kw(src, s, e, "in"::String) { TokenKind::KwIn }
   else if is_kw(src, s, e, "if"::String) { TokenKind::KwIf }
   else { TokenKind::Ident }
}

fn kw3(src: Region, s: Int, e: Int) -> TokenKind {
   if is_kw(src, s, e, "mod"::String) { TokenKind::KwMod }
   else if is_kw(src, s, e, "rec"::String) { TokenKind::KwRec }
   else if is_kw(src, s, e, "let"::String) { TokenKind::KwLet }
   else if is_kw(src, s, e, "mut"::String) { TokenKind::KwMut }
   else if is_kw(src, s, e, "for"::String) { TokenKind::KwFor }
   else if is_kw(src, s, e, "not"::String) { TokenKind::KwNot }
   else if is_kw(src, s, e, "and"::String) { TokenKind::KwAnd }
   else { TokenKind::Ident }
}

fn kw4(src: Region, s: Int, e: Int) -> TokenKind {
   if is_kw(src, s, e, "data"::String) { TokenKind::KwData }
   else if is_kw(src, s, e, "type"::String) { TokenKind::KwType }
   else if is_kw(src, s, e, "test"::String) { TokenKind::KwTest }
   else if is_kw(src, s, e, "seed"::String) { TokenKind::KwSeed }
   else if is_kw(src, s, e, "true"::String) { TokenKind::KwTrue }
   else if is_kw(src, s, e, "with"::String) { TokenKind::KwWith }
   else if is_kw(src, s, e, "impl"::String) { TokenKind::KwImpl }
   else if is_kw(src, s, e, "else"::String) { TokenKind::KwElse }
   else if is_kw(src, s, e, "when"::String) { TokenKind::KwWhen }
   else if is_kw(src, s, e, "trap"::String) { TokenKind::KwTrap }
   else { TokenKind::Ident }
}

fn kw5(src: Region, s: Int, e: Int) -> TokenKind {
   if is_kw(src, s, e, "const"::String) { TokenKind::KwConst }
   else if is_kw(src, s, e, "trait"::String) { TokenKind::KwTrait }
   else if is_kw(src, s, e, "actor"::String) { TokenKind::KwActor }
   else if is_kw(src, s, e, "state"::String) { TokenKind::KwState }
   else if is_kw(src, s, e, "while"::String) { TokenKind::KwWhile }
   else if is_kw(src, s, e, "match"::String) { TokenKind::KwMatch }
   else if is_kw(src, s, e, "false"::String) { TokenKind::KwFalse }
   else if is_kw(src, s, e, "where"::String) { TokenKind::KwWhere }
   else if is_kw(src, s, e, "defer"::String) { TokenKind::KwDefer }
   else { TokenKind::Ident }
}

fn kw6(src: Region, s: Int, e: Int) -> TokenKind {
   if is_kw(src, s, e, "record"::String) { TokenKind::KwRecord }
   else if is_kw(src, s, e, "effect"::String) { TokenKind::KwEffect }
   else if is_kw(src, s, e, "return"::String) { TokenKind::KwReturn }
   else { TokenKind::Ident }
}

fn kw_long(src: Region, s: Int, e: Int) -> TokenKind {
   if is_kw(src, s, e, "newtype"::String) { TokenKind::KwNewtype }
   else if is_kw(src, s, e, "receive"::String) { TokenKind::KwReceive }
   else if is_kw(src, s, e, "provides"::String) { TokenKind::KwProvides }
   else if is_kw(src, s, e, "composes"::String) { TokenKind::KwComposes }
   else if is_kw(src, s, e, "operator"::String) { TokenKind::KwOperator }
   else if is_kw(src, s, e, "intrinsic"::String) { TokenKind::KwIntrinsic }
   else if is_kw(src, s, e, "concurrency"::String) { TokenKind::KwConcurrency }
   else { TokenKind::Ident }
}

fn ident_kind(src: Region, s: Int, e: Int) -> TokenKind {
   let n = e - s;
   if n == 2 { kw2(src, s, e) }
   else if n == 3 { kw3(src, s, e) }
   else if n == 4 { kw4(src, s, e) }
   else if n == 5 { kw5(src, s, e) }
   else if n == 6 { kw6(src, s, e) }
   else if n >= 7 { kw_long(src, s, e) }
   else { TokenKind::Ident }
}

// ── the token forms ───────────────────────────────────────────────────────

fn lex_word(src: Region, len: Int, s: Int) -> Token {
   let e = scan_ident_end(src, len, s);
   if (e - s) == 1 && byte_at(src, s) == 95::u8 {
      mk(TokenKind::Underscore, s, e)
   } else {
      mk(ident_kind(src, s, e), s, e)
   }
}

fn is_float_point(src: Region, len: Int, i: Int) -> Bool {
   ((i + 1) < len && byte_at(src, i) == 46::u8) && is_digit(byte_at(src, i + 1))
}

// `0x` / `0b` / `0o` — int_lit's declared residue bytes (Grammar.ckx
// terminal layer); the base body is an alnum run.
fn is_base_prefix(src: Region, len: Int, s: Int) -> Bool {
   let b1 = peek(src, len, s + 1);
   (byte_at(src, s) == 48::u8 && ((b1 == 120::u8 || b1 == 98::u8) || b1 == 111::u8)) && is_alnum(peek(src, len, s + 2))
}

fn lex_number(src: Region, len: Int, s: Int) -> Token {
   if is_base_prefix(src, len, s) {
      mk(TokenKind::IntLit, s, scan_ident_end(src, len, s + 2))
   } else {
      let e = scan_digits_end(src, len, s);
      if is_float_point(src, len, e) {
         mk(TokenKind::FloatLit, s, scan_digits_end(src, len, e + 1))
      } else {
         mk(TokenKind::IntLit, s, e)
      }
   }
}

fn lex_str(src: Region, len: Int, s: Int) -> Token =
   mk(TokenKind::StrLit, s, scan_str_end(src, len, s + 1))

fn lex_pattern(src: Region, len: Int, s: Int) -> Token =
   mk(TokenKind::PatternLit, s, scan_pattern_end(src, len, s + 1))

// A char literal is at most 4 bytes wide (Grammar.ckx: `'\t'`): the quote,
// an optional backslash, the character, the closing quote.
fn lex_char(src: Region, len: Int, s: Int) -> Token {
   let e = if peek(src, len, s + 1) == 92::u8 { s + 4 } else { s + 3 };
   if e <= len && byte_at(src, e - 1) == 39::u8 {
      mk(TokenKind::CharLit, s, e)
   } else {
      mk(TokenKind::Error, s, len)
   }
}

// ── punctuation and glyphs — longest match first ──────────────────────────

fn lex_dot(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 46::u8 && peek(src, len, s + 2) == 61::u8 { mk(TokenKind::DotDotEq, s, s + 3) }
   else if peek(src, len, s + 1) == 46::u8 { mk(TokenKind::DotDot, s, s + 2) }
   else { mk(TokenKind::Dot, s, s + 1) }
}

fn lex_colon(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 58::u8 { mk(TokenKind::ColonColon, s, s + 2) }
   else { mk(TokenKind::Colon, s, s + 1) }
}

fn lex_lparen(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 124::u8 { mk(TokenKind::LPipeParen, s, s + 2) }
   else { mk(TokenKind::LParen, s, s + 1) }
}

fn lex_pipe(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 41::u8 { mk(TokenKind::RPipeParen, s, s + 2) }
   else if peek(src, len, s + 1) == 124::u8 { mk(TokenKind::Glyph, s, s + 2) }
   else { mk(TokenKind::Glyph, s, s + 1) }
}

fn lex_minus(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 62::u8 { mk(TokenKind::Arrow, s, s + 2) }
   else { mk(TokenKind::Glyph, s, s + 1) }
}

fn lex_eq(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 62::u8 { mk(TokenKind::FatArrow, s, s + 2) }
   else if peek(src, len, s + 1) == 61::u8 { mk(TokenKind::Glyph, s, s + 2) }
   else { mk(TokenKind::Eq, s, s + 1) }
}

fn lex_lt(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 61::u8 || peek(src, len, s + 1) == 60::u8 { mk(TokenKind::Glyph, s, s + 2) }
   else { mk(TokenKind::Lt, s, s + 1) }
}

fn lex_gt(src: Region, len: Int, s: Int) -> Token {
   if peek(src, len, s + 1) == 61::u8 || peek(src, len, s + 1) == 62::u8 { mk(TokenKind::Glyph, s, s + 2) }
   else { mk(TokenKind::Gt, s, s + 1) }
}

// & ! + * / % ^ ~ ? — operator glyphs; membership is Operators.ck's, the
// lexer only knows the class. `&&` and `!=` are the two-byte members.
fn is_glyph_byte(b: u8) -> Bool {
   (((b == 38::u8 || b == 33::u8) || (b == 43::u8 || b == 42::u8)) || ((b == 47::u8 || b == 37::u8) || (b == 94::u8 || b == 126::u8))) || b == 63::u8
}

fn lex_glyph(src: Region, len: Int, s: Int) -> Token {
   let b = byte_at(src, s);
   if is_glyph_byte(b) {
      if (b == 38::u8 && peek(src, len, s + 1) == 38::u8) || (b == 33::u8 && peek(src, len, s + 1) == 61::u8) {
         mk(TokenKind::Glyph, s, s + 2)
      } else {
         mk(TokenKind::Glyph, s, s + 1)
      }
   } else {
      mk(TokenKind::Error, s, s + 1)
   }
}

fn lex_punct(src: Region, len: Int, s: Int) -> Token {
   let b = byte_at(src, s);
   if b == 46::u8 { lex_dot(src, len, s) }
   else if b == 58::u8 { lex_colon(src, len, s) }
   else if b == 40::u8 { lex_lparen(src, len, s) }
   else if b == 124::u8 { lex_pipe(src, len, s) }
   else if b == 45::u8 { lex_minus(src, len, s) }
   else if b == 61::u8 { lex_eq(src, len, s) }
   else if b == 60::u8 { lex_lt(src, len, s) }
   else if b == 62::u8 { lex_gt(src, len, s) }
   else if b == 123::u8 { mk(TokenKind::LBrace, s, s + 1) }
   else if b == 125::u8 { mk(TokenKind::RBrace, s, s + 1) }
   else if b == 41::u8 { mk(TokenKind::RParen, s, s + 1) }
   else if b == 91::u8 { mk(TokenKind::LBracket, s, s + 1) }
   else if b == 93::u8 { mk(TokenKind::RBracket, s, s + 1) }
   else if b == 59::u8 { mk(TokenKind::Semi, s, s + 1) }
   else if b == 44::u8 { mk(TokenKind::Comma, s, s + 1) }
   else { lex_glyph(src, len, s) }
}

// ── the lexer — pull one token from `pos` ─────────────────────────────────

fn next_token(src: Region, len: Int, pos: Int) -> Token {
   let start = skip_trivia(src, len, pos);
   if start >= len {
      mk(TokenKind::Eof, start, start)
   } else {
      let b = byte_at(src, start);
      if is_alpha(b) { lex_word(src, len, start) }
      else if is_digit(b) { lex_number(src, len, start) }
      else if b == 34::u8 { lex_str(src, len, start) }
      else if b == 39::u8 { lex_char(src, len, start) }
      else if b == 96::u8 { lex_pattern(src, len, start) }
      else { lex_punct(src, len, start) }
   }
}

// Convenience over a String value.
fn next_token_of(s: String, pos: Int) -> Token =
   next_token(Bytes::of_str(s), Bytes::str_len(s), pos)

// ── the kind code — one number per kind, the observable the tests read ────

fn kw_code(k: TokenKind) -> Int =
   match k {
      TokenKind::KwMod -> 101,
      TokenKind::KwProvides -> 102,
      TokenKind::KwOr -> 103,
      TokenKind::KwFn -> 104,
      TokenKind::KwFnTy -> 105,
      TokenKind::KwRecord -> 106,
      TokenKind::KwComposes -> 107,
      TokenKind::KwData -> 108,
      TokenKind::KwNewtype -> 109,
      TokenKind::KwType -> 110,
      TokenKind::KwConst -> 111,
      TokenKind::KwRec -> 112,
      TokenKind::KwEffect -> 113,
      TokenKind::KwWhere -> 114,
      TokenKind::KwIs -> 115,
      TokenKind::KwAnd -> 116,
      TokenKind::KwNot -> 117,
      TokenKind::KwIntrinsic -> 118,
      TokenKind::KwTrait -> 119,
      TokenKind::KwImpl -> 120,
      TokenKind::KwActor -> 121,
      TokenKind::KwReceive -> 122,
      TokenKind::KwConcurrency -> 123,
      TokenKind::KwTest -> 124,
      TokenKind::KwSeed -> 125,
      TokenKind::KwState -> 126,
      TokenKind::KwOperator -> 127,
      TokenKind::KwLet -> 128,
      TokenKind::KwMut -> 129,
      TokenKind::KwDefer -> 130,
      TokenKind::KwReturn -> 131,
      TokenKind::KwTrap -> 132,
      TokenKind::KwWhile -> 133,
      TokenKind::KwFor -> 134,
      TokenKind::KwIn -> 135,
      TokenKind::KwIf -> 136,
      TokenKind::KwElse -> 137,
      TokenKind::KwMatch -> 138,
      TokenKind::KwWhen -> 139,
      TokenKind::KwTrue -> 140,
      TokenKind::KwFalse -> 141,
      TokenKind::KwWith -> 142,
      _ -> 0,
   }

fn kind_code(k: TokenKind) -> Int =
   match k {
      TokenKind::Ident -> 1,
      TokenKind::IntLit -> 2,
      TokenKind::FloatLit -> 3,
      TokenKind::StrLit -> 4,
      TokenKind::CharLit -> 5,
      TokenKind::PatternLit -> 6,
      TokenKind::Glyph -> 7,
      TokenKind::LBrace -> 40,
      TokenKind::RBrace -> 41,
      TokenKind::LParen -> 42,
      TokenKind::RParen -> 43,
      TokenKind::LBracket -> 44,
      TokenKind::RBracket -> 45,
      TokenKind::LPipeParen -> 46,
      TokenKind::RPipeParen -> 47,
      TokenKind::Lt -> 48,
      TokenKind::Gt -> 49,
      TokenKind::ColonColon -> 50,
      TokenKind::Colon -> 51,
      TokenKind::Semi -> 52,
      TokenKind::Comma -> 53,
      TokenKind::Dot -> 54,
      TokenKind::DotDot -> 55,
      TokenKind::DotDotEq -> 56,
      TokenKind::Arrow -> 57,
      TokenKind::FatArrow -> 58,
      TokenKind::Eq -> 59,
      TokenKind::Underscore -> 60,
      TokenKind::Eof -> 98,
      TokenKind::Error -> 99,
      _ -> kw_code(k),
   }

// ── tests — the machine's word on every claim above (Law 3) ──────────────

test fn digit_class_covers_exactly_the_decimal_range() -> Unit {
   Assert::check(is_digit(48::u8), "byte '0' is a digit");
   Assert::check(is_digit(57::u8), "byte '9' is a digit");
   Assert::check(!is_digit(47::u8), "byte '/' is not a digit");
   Assert::check(!is_digit(58::u8), "byte ':' is not a digit");
}

test fn alpha_class_covers_letters_and_underscore_only() -> Unit {
   Assert::check(is_alpha(97::u8), "byte 'a' is alpha");
   Assert::check(is_alpha(122::u8), "byte 'z' is alpha");
   Assert::check(is_alpha(65::u8), "byte 'A' is alpha");
   Assert::check(is_alpha(95::u8), "byte '_' is alpha (identifier-start)");
   Assert::check(!is_alpha(48::u8), "byte '0' is not alpha");
}

test fn ws_class_covers_the_four_whitespace_bytes() -> Unit {
   Assert::check(is_ws(32::u8), "space is whitespace");
   Assert::check(is_ws(9::u8), "tab is whitespace");
   Assert::check(is_ws(13::u8), "CR is whitespace");
   Assert::check(is_ws(10::u8), "LF is whitespace");
   Assert::check(!is_ws(97::u8), "byte 'a' is not whitespace");
}

test fn the_fn_keyword_lexes_to_its_own_kind() -> Unit {
   let t = next_token_of("fn"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::KwFn), "the spelling fn lexes to KwFn");
   Assert::check(t.span.start == 0, "the keyword starts at byte 0");
   Assert::check(t.span.end == 2, "the keyword spans two bytes");
}

test fn a_plain_name_lexes_to_ident() -> Unit {
   let t = next_token_of("main"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::Ident), "a non-keyword word is an Ident");
   Assert::check(t.span.end == 4, "the ident spans its four bytes");
}

test fn pulling_twice_walks_keyword_then_name() -> Unit {
   let t1 = next_token_of("fn  main"::String, 0);
   let t2 = next_token_of("fn  main"::String, t1.span.end);
   Assert::check(kind_code(t1.kind) == kind_code(TokenKind::KwFn), "first pull is the keyword");
   Assert::check(kind_code(t2.kind) == kind_code(TokenKind::Ident), "second pull is the name");
   Assert::check(t2.span.start == 4, "the name starts past the doubled space");
   Assert::check(t2.span.end == 8, "the name ends at the source end");
}

test fn a_line_comment_is_trivia() -> Unit {
   let t = next_token_of("// c\nfn"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::KwFn), "the comment is skipped to the keyword");
   Assert::check(t.span.start == 5, "the keyword starts past the newline");
}

test fn an_integer_lexes_to_int_lit() -> Unit {
   let t = next_token_of("123"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::IntLit), "digits lex to IntLit");
   Assert::check(t.span.end == 3, "the literal spans its three digits");
}

test fn a_decimal_lexes_to_float_lit() -> Unit {
   let t = next_token_of("1.25"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::FloatLit), "a decimal point makes a FloatLit");
   Assert::check(t.span.end == 4, "the literal spans all four bytes");
}

test fn the_arrow_outmatches_minus() -> Unit {
   let t = next_token_of("->"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::Arrow), "-> lexes as Arrow, not minus");
   Assert::check(t.span.end == 2, "the arrow spans two bytes");
}

test fn dot_dot_eq_takes_the_longest_match() -> Unit {
   let t = next_token_of("..="::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::DotDotEq), "..= wins over .. and .");
   Assert::check(t.span.end == 3, "the range sigil spans three bytes");
}

test fn the_pipe_parens_lex_as_their_own_kinds() -> Unit {
   let t1 = next_token_of("(|"::String, 0);
   let t2 = next_token_of("|)"::String, 0);
   Assert::check(kind_code(t1.kind) == kind_code(TokenKind::LPipeParen), "(| is one token");
   Assert::check(kind_code(t2.kind) == kind_code(TokenKind::RPipeParen), "|) is one token");
}

test fn double_colon_outmatches_colon() -> Unit {
   let t = next_token_of("::"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::ColonColon), ":: wins over :");
}

test fn an_operator_pair_lexes_as_one_glyph() -> Unit {
   let t = next_token_of("&&"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::Glyph), "&& is a Glyph");
   Assert::check(t.span.end == 2, "the pair is one two-byte token");
}

test fn the_longest_keyword_is_recognized() -> Unit {
   let t = next_token_of("concurrency"::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::KwConcurrency), "concurrency lexes to its keyword");
   Assert::check(t.span.end == 11, "the keyword spans eleven bytes");
}

test fn a_lone_underscore_is_its_own_token() -> Unit {
   let t1 = next_token_of("_"::String, 0);
   let t2 = next_token_of("_x"::String, 0);
   Assert::check(kind_code(t1.kind) == kind_code(TokenKind::Underscore), "_ alone is Underscore");
   Assert::check(kind_code(t2.kind) == kind_code(TokenKind::Ident), "_x is an Ident");
}

test fn empty_source_lexes_to_eof() -> Unit {
   let t = next_token_of(""::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::Eof), "empty source is Eof");
   Assert::check(t.span.start == 0, "Eof sits at byte 0");
}

test fn a_string_literal_spans_its_quotes() -> Unit {
   let t = next_token_of("\"hi\""::String, 0);
   Assert::check(kind_code(t.kind) == kind_code(TokenKind::StrLit), "a quoted run is a StrLit");
   Assert::check(t.span.end == 4, "the literal includes both quotes");
}
