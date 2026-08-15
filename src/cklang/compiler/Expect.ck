mod Expect

// Step expectations over the token stream: each pulls ONE token at a byte
// position and returns the position after it, or a negative refusal. A
// negative position IN propagates unchanged, so a walk checks once at its
// end — the pattern every recognizer stage shares. No token buffer, no
// cursor: the position is a number in the caller's frame (Law 1).

// The next token at `pos` has kind `code` (Lexer::kind_code's table), or
// the refusal. A negative `pos` propagates as itself.
fn kind(src: Region, len: Int, pos: Int, code: Int) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == code { t.span.end } else { 0 - 1 }
   }
}

// The next token at `pos` is an Ident spelling exactly `w`, or the
// refusal. A negative `pos` propagates as itself.
fn word(src: Region, len: Int, pos: Int, w: String) -> Int {
   if pos < 0 { pos }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) == 1 && Token::word_is(src, t, w) { t.span.end } else { 0 - 1 }
   }
}

// ── tests — the machine's word (Law 3) ────────────────────────────────────

test fn a_met_expectation_returns_the_position_after() -> Unit {
   let s = "fn main"::String;
   let src = Bytes::of_str(s);
   let p1 = kind(src, Bytes::str_len(s), 0, 104);
   let p2 = word(src, Bytes::str_len(s), p1, "main"::String);
   Assert::check(p1 == 2, "the keyword ends at byte 2");
   Assert::check(p2 == 7, "the word ends at byte 7");
}

test fn a_missed_expectation_is_the_refusal() -> Unit {
   let s = "fn main"::String;
   let src = Bytes::of_str(s);
   Assert::check(kind(src, Bytes::str_len(s), 0, 101) == 0 - 1, "fn is not mod");
   Assert::check(word(src, Bytes::str_len(s), 3, "other"::String) == 0 - 1, "main is not other");
}

test fn a_negative_position_propagates_unchanged() -> Unit {
   let s = "fn"::String;
   let src = Bytes::of_str(s);
   Assert::check(kind(src, Bytes::str_len(s), 0 - 1, 104) == 0 - 1, "-1 stays -1 through kind");
   Assert::check(kind(src, Bytes::str_len(s), 0 - 2, 104) == 0 - 2, "-2 stays -2 through kind");
   Assert::check(word(src, Bytes::str_len(s), 0 - 2, "fn"::String) == 0 - 2, "-2 stays -2 through word");
}
