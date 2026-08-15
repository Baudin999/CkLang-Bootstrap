mod Recognize

// The recognizer: lexer tokens → the ONE accepted program shape,
//
//    mod Main
//    [const NAME: Int = <int_lit>;   |   const NAME: u8 = <int_lit>;]
//    fn main() -> Int { <tail> }
//
// where <tail> is the literal itself, the bare NAME of an `Int`-declared
// const, or `(NAME)::Int` for a `u8`-declared const (the explicit widening
// — a bare `NAME::Int` parses as a qualified path). The exit value is in
// 0..=255 (the exit-immediate range; larger would truncate — Law 4), and
// the pairing is exact both directions: a bare-name tail requires the
// `Int` declaration, the coerced tail the `u8` one. Anything else is an
// ordinary returned error, never a crash: `Outcome.ok` false with `err`
// naming which law refused (1 = not the accepted shape, 2 = value outside
// the exit range). The walk holds no token buffer — each step pulls one
// token and carries the next byte position in the frame the compiler
// placed.

record Outcome { ok: Bool, err: Int, value: Int }

// The optional const declaration's parse: `present` false means the shape
// simply had none (`after` = the unmoved position); `after` -1 means a
// `const` keyword began something that is not the accepted declaration.
record ConstHead { present: Bool, u8_typed: Bool, name_s: Int, name_e: Int, value: Int, after: Int }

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
// 111 KwConst, 1 Ident, 42 LParen, 43 RParen, 50 ColonColon, 51 Colon,
// 52 Semi, 57 Arrow, 59 Eq, 40 LBrace, 2 IntLit, 41 RBrace, 98 Eof.

fn no_const(pos: Int) -> ConstHead =
   ConstHead { present: false, u8_typed: false, name_s: 0, name_e: 0, value: 0, after: pos }

fn bad_const() -> ConstHead =
   ConstHead { present: true, u8_typed: false, name_s: 0, name_e: 0, value: 0, after: 0 - 1 }

// Parse the optional `const NAME: Int|u8 = <int_lit>;` after the module
// header. No `const` keyword at `pos` — the shape simply has none.
fn parse_const(src: Region, len: Int, pos: Int) -> ConstHead {
   if pos < 0 { bad_const() }
   else {
      let kw = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(kw.kind) != 111 { no_const(pos) }
      else {
         let name = Lexer::next_token(src, len, kw.span.end);
         if Lexer::kind_code(name.kind) != 1 { bad_const() }
         else {
            let pc = expect_kind(src, len, name.span.end, 51);   // ':'
            let is_int = expect_word(src, len, pc, "Int"::String) >= 0;
            let is_u8 = expect_word(src, len, pc, "u8"::String) >= 0;
            if !is_int && !is_u8 { bad_const() }
            else {
               let ty = Lexer::next_token(src, len, pc);
               let pe = expect_kind(src, len, ty.span.end, 59);  // '='
               if pe < 0 { bad_const() }
               else {
                  let lit = Lexer::next_token(src, len, pe);
                  if Lexer::kind_code(lit.kind) == 2 && all_digits(src, lit.span.start, lit.span.end) {
                     let ps = expect_kind(src, len, lit.span.end, 52);   // ';'
                     if ps < 0 { bad_const() }
                     else {
                        ConstHead {
                           present: true,
                           u8_typed: is_u8,
                           name_s: name.span.start,
                           name_e: name.span.end,
                           value: digits_value(src, lit.span.start, lit.span.end, 0),
                           after: ps,
                        }
                     }
                  } else { bad_const() }
               }
            }
         }
      }
   }
}

// Whether token `t` spells exactly the const's declared name.
fn names_match(src: Region, t: Token, cd: ConstHead) -> Bool {
   word_len(t) == (cd.name_e - cd.name_s)
      && Bytes::byte_eq(word_region(src, t), Region { offset: src.offset + cd.name_s::usize, size: (cd.name_e - cd.name_s)::usize }, word_len(t))
}

// The exit value in range, or the range refusal — the one check every
// accepted tail funnels through.
fn accept(v: Int) -> Outcome {
   if v > 255 { range_err() }
   else { Outcome { ok: true, err: 0, value: v } }
}

// The tail: the literal itself, the bare NAME of an `Int` const, or
// `(NAME)::Int` for a `u8` const — exact both directions. Returns the
// position after the tail, -1 on refusal, with the value via `accept` at
// the caller.
fn tail_value(src: Region, len: Int, pos: Int, cd: ConstHead) -> Outcome {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 2 && all_digits(src, t.span.start, t.span.end) {
      close_shape(src, len, t.span.end, accept(digits_value(src, t.span.start, t.span.end, 0)))
   } else if Lexer::kind_code(t.kind) == 1 {
      if (cd.present && !cd.u8_typed) && names_match(src, t, cd) {
         close_shape(src, len, t.span.end, accept(cd.value))
      } else { shape_err() }
   } else if Lexer::kind_code(t.kind) == 42 {
      let name = Lexer::next_token(src, len, t.span.end);
      if ((cd.present && cd.u8_typed) && Lexer::kind_code(name.kind) == 1) && names_match(src, name, cd) {
         let pr = expect_kind(src, len, name.span.end, 43);   // ')'
         let pcc = expect_kind(src, len, pr, 50);             // '::'
         let pi = expect_word(src, len, pcc, "Int"::String);
         if pi < 0 { shape_err() }
         else { close_shape(src, len, pi, accept(cd.value)) }
      } else { shape_err() }
   } else { shape_err() }
}

// `}` then Eof after the tail — the shape ends exactly there.
fn close_shape(src: Region, len: Int, pos: Int, out: Outcome) -> Outcome {
   let p10 = expect_kind(src, len, pos, 41);   // '}'
   let p11 = expect_kind(src, len, p10, 98);   // Eof
   if p11 < 0 { shape_err() } else { out }
}

fn recognize(src: Region, len: Int) -> Outcome {
   let p1 = expect_kind(src, len, 0, 101);        // 'mod'
   let p2 = expect_word(src, len, p1, "Main"::String);
   let cd = parse_const(src, len, p2);
   if cd.after < 0 { shape_err() }
   else {
      let p3 = expect_kind(src, len, cd.after, 104); // 'fn'
      let p4 = expect_word(src, len, p3, "main"::String);
      let p5 = expect_kind(src, len, p4, 42);        // '('
      let p6 = expect_kind(src, len, p5, 43);        // ')'
      let p7 = expect_kind(src, len, p6, 57);        // '->'
      let p8 = expect_word(src, len, p7, "Int"::String);
      let p9 = expect_kind(src, len, p8, 40);        // '{'
      if p9 < 0 { shape_err() }
      else { tail_value(src, len, p9, cd) }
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

test fn an_int_const_names_the_exit_code() -> Unit {
   let o = recognize_str("mod Main\nconst C: Int = 42;\nfn main() -> Int { C }"::String);
   Assert::check(o.ok, "the Int-const shape is accepted");
   Assert::check(o.value == 42, "the exit value is the const's");
}

test fn a_u8_const_widens_through_the_coercion() -> Unit {
   let o = recognize_str("mod Main\nconst E: u8 = 42;\nfn main() -> Int { (E)::Int }"::String);
   Assert::check(o.ok, "the u8-const shape is accepted");
   Assert::check(o.value == 42, "the exit value is the const's");
}

test fn the_tail_name_must_match_the_declared_const() -> Unit {
   let o = recognize_str("mod Main\nconst C: Int = 42;\nfn main() -> Int { D }"::String);
   Assert::check(!o.ok, "a tail naming an undeclared const refuses");
   Assert::check(o.err == 1, "the refusal names the shape law");
}

test fn the_tail_form_matches_the_declared_type_exactly() -> Unit {
   let bare_u8 = recognize_str("mod Main\nconst C: u8 = 42;\nfn main() -> Int { C }"::String);
   let coerced_int = recognize_str("mod Main\nconst C: Int = 42;\nfn main() -> Int { (C)::Int }"::String);
   Assert::check(!bare_u8.ok, "a u8 const needs the explicit widening");
   Assert::check(!coerced_int.ok, "an Int const is already the exit width");
}

test fn a_const_past_the_exit_range_is_a_range_error() -> Unit {
   let o = recognize_str("mod Main\nconst C: Int = 300;\nfn main() -> Int { C }"::String);
   Assert::check(!o.ok, "300 cannot be an exit immediate, named or not");
   Assert::check(o.err == 2, "the refusal names the range law");
}
