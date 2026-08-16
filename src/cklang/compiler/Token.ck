mod Token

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
