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

// The span `sp` of `src` spells exactly the word `w` — the one spelling
// comparison against a literal word.
fn span_is(src: Region, sp: Span, w: String) -> Bool {
   (sp.end - sp.start) == Bytes::str_len(w)
      && Bytes::byte_eq(span_region(src, sp.start, sp.end), Bytes::of_str(w), Bytes::str_len(w))
}

// Token `t` spells exactly the word `w` — `span_is` over the token's span,
// exactly as `word_region` is `span_region` over it.
fn word_is(src: Region, t: Token, w: String) -> Bool = span_is(src, t.span, w)

// ── tests — the machine's word (Law 3) ────────────────────────────────────

test fn a_span_reads_back_its_own_bytes() -> Unit {
   let src = Bytes::of_str("const A"::String);
   let t = Token { kind: TokenKind::Ident, span: Span { start: 6, end: 7 } };
   Assert::check(word_len(t) == 1, "the span's length is its byte count");
   Assert::check(word_is(src, t, "A"::String), "the span spells its bytes");
   Assert::check(!word_is(src, t, "B"::String), "a different word does not match");
   Assert::check(span_is(src, t.span, "A"::String), "the span form reads the same bytes");
   Assert::check(!span_is(src, Span { start: 0, end: 5 }, "A"::String), "a longer span is not the word");
}

test fn span_equality_is_spelling_equality() -> Unit {
   let src = Bytes::of_str("ab ab ac"::String);
   Assert::check(span_eq(src, 0, 2, 3, 5), "two spans of the same spelling are equal");
   Assert::check(!span_eq(src, 0, 2, 6, 8), "a different spelling is not equal");
   Assert::check(!span_eq(src, 0, 2, 3, 4), "a different length is not equal");
}
