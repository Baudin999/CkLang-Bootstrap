mod Recognize

// The recognizer: lexer tokens → the ONE accepted program shape,
//
//    mod Main
//    fn main() -> Int { <int_lit> }
//
// with the literal in 0..=255 (the exit-immediate range; a larger literal
// would truncate at the exit boundary, and nothing truncates — Law 4).
// Anything else is an ordinary returned error, never a crash: `Outcome.ok`
// false with `err` naming which law refused (1 = not the accepted shape,
// 2 = literal outside the exit range). The walk holds no token buffer —
// each step pulls one token and carries the next byte position in the
// frame the compiler placed.

record Outcome { ok: Bool, err: Int, value: Int }

fn shape_err() -> Outcome = Outcome { ok: false, err: 1, value: 0 }

fn range_err() -> Outcome = Outcome { ok: false, err: 2, value: 0 }

// ── spelling comparison over a token's span ───────────────────────────────

fn word_len(t: Token) -> Int = t.span.end - t.span.start

fn word_region(src: Region, t: Token) -> Region =
   Region { offset: src.offset + t.span.start::usize, size: word_len(t)::usize }

fn word_is(src: Region, t: Token, w: String) -> Bool {
   word_len(t) == Bytes::str_len(w)
      && Bytes::byte_eq(word_region(src, t), Bytes::of_str(w), Bytes::str_len(w))
}

// ── step expectations — each returns the next byte position, -1 on refusal;
// a -1 in propagates unchanged, so one check at the walk's end suffices ──

fn expect_kind(src: Region, len: Int, pos: Int, code: Int) -> Int {
   if pos < 0 { 0 - 1 }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == code { t.span.end } else { 0 - 1 }
   }
}

fn expect_word(src: Region, len: Int, pos: Int, w: String) -> Int {
   if pos < 0 { 0 - 1 }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 1 && word_is(src, t, w) { t.span.end } else { 0 - 1 }
   }
}

// ── the literal — digits to a value, bounded by int_lit's declared width ──

fn rec<24> all_digits(src: Region, s: Int, e: Int) -> Bool {
   if s >= e { true }
   else if Bytes::at(src, s) >= 48::u8 && Bytes::at(src, s) <= 57::u8 { all_digits(src, s + 1, e) }
   else { false }
}

fn rec<24> digits_value(src: Region, s: Int, e: Int, acc: Int) -> Int {
   if s >= e { acc }
   else if acc > 255 { acc }
   else { digits_value(src, s + 1, e, acc * 10 + (Bytes::at(src, s)::Int - 48)) }
}

// ── the walk — the accepted shape, token by token ─────────────────────────
// Kind codes are Lexer::kind_code's published table: 101 KwMod, 104 KwFn,
// 1 Ident, 42 LParen, 43 RParen, 57 Arrow, 40 LBrace, 2 IntLit, 41 RBrace,
// 98 Eof.

fn recognize(src: Region, len: Int) -> Outcome {
   let p1 = expect_kind(src, len, 0, 101);        // 'mod'
   let p2 = expect_word(src, len, p1, "Main"::String);
   let p3 = expect_kind(src, len, p2, 104);       // 'fn'
   let p4 = expect_word(src, len, p3, "main"::String);
   let p5 = expect_kind(src, len, p4, 42);        // '('
   let p6 = expect_kind(src, len, p5, 43);        // ')'
   let p7 = expect_kind(src, len, p6, 57);        // '->'
   let p8 = expect_word(src, len, p7, "Int"::String);
   let p9 = expect_kind(src, len, p8, 40);        // '{'
   if p9 < 0 { shape_err() }
   else {
      let lit = Lexer::next_token(src, len, p9);
      if Lexer::kind_code(lit.kind) == 2 && all_digits(src, lit.span.start, lit.span.end) {
         let p10 = expect_kind(src, len, lit.span.end, 41);  // '}'
         let p11 = expect_kind(src, len, p10, 98);           // Eof
         if p11 < 0 { shape_err() }
         else {
            let v = digits_value(src, lit.span.start, lit.span.end, 0);
            if v > 255 { range_err() }
            else { Outcome { ok: true, err: 0, value: v } }
         }
      } else { shape_err() }
   }
}

// Convenience over a String value — the test surface.
fn recognize_str(s: String) -> Outcome =
   recognize(Bytes::of_str(s), Bytes::str_len(s))

// ── tests — the machine's word (Law 3) ────────────────────────────────────

test fn the_accepted_shape_yields_its_literal() -> Unit {
   let o = recognize_str("mod Main\n\nfn main() -> Int {\n   42\n}\n"::String);
   Assert::check(o.ok, "the canonical program is accepted");
   Assert::check(o.value == 42, "the literal is the outcome value");
}

test fn comments_and_spacing_are_trivia_to_the_shape() -> Unit {
   let o = recognize_str("// c\nmod Main\nfn main() -> Int { 7 }"::String);
   Assert::check(o.ok, "trivia does not change the shape");
   Assert::check(o.value == 7, "the literal still reads through trivia");
}

test fn the_extremes_of_the_exit_range_are_accepted() -> Unit {
   let lo = recognize_str("mod Main\nfn main() -> Int { 0 }"::String);
   let hi = recognize_str("mod Main\nfn main() -> Int { 255 }"::String);
   Assert::check(lo.ok && lo.value == 0, "0 is a lawful exit immediate");
   Assert::check(hi.ok && hi.value == 255, "255 is a lawful exit immediate");
}

test fn a_literal_past_the_exit_range_is_a_range_error() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 256 }"::String);
   Assert::check(!o.ok, "256 cannot be an exit immediate");
   Assert::check(o.err == 2, "the refusal names the range law");
}

test fn a_wrong_module_name_is_a_shape_error() -> Unit {
   let o = recognize_str("mod Other\nfn main() -> Int { 42 }"::String);
   Assert::check(!o.ok, "the shape is mod Main, nothing else");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn a_missing_body_is_a_shape_error() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { }"::String);
   Assert::check(!o.ok, "an empty body has no literal");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn trailing_tokens_past_the_shape_are_refused() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 42 } fn"::String);
   Assert::check(!o.ok, "the shape ends at Eof, not at the brace");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn a_hex_literal_is_not_the_decimal_shape() -> Unit {
   let o = recognize_str("mod Main\nfn main() -> Int { 0x2a }"::String);
   Assert::check(!o.ok, "the exit literal is decimal digits only");
   Assert::check(o.err == 1, "the refusal names the shape law");
}
