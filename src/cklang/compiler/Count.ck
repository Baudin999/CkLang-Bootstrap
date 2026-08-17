mod Count

// The measure pass — bodies and cells. The declarations and the module's
// whole doc are Count.ckh's (Law 2: one declaration, and the header is where
// it stands).
//
// Nothing calls this module yet, and that is deliberate: a counted actual can
// only replace a hand-picked cap once every table is built from it, and until
// then the counter must be impossible to break the pipeline with. Its cells
// are the whole of its claim (Law 3).

// ── the token codes this walk compares against ────────────────────────────
// `Lexer::kind_code`'s own numbers, spelled here once and PINNED to their
// kinds by `the_codes_are_the_lexers_own`. A comparison against a number the
// lexer has moved is a SILENT miscount — the worst failure a measure pass can
// have — so the pin is a cell and not a comment: it fails the day one moves.

const K_IDENT: Int = 1;
const K_LBRACE: Int = 40;
const K_RBRACE: Int = 41;
const K_LPAREN: Int = 42;
const K_RPAREN: Int = 43;
const K_LPIPE: Int = 46;
const K_RPIPE: Int = 47;
const K_COLON: Int = 51;
const K_EOF: Int = 98;
const K_FN: Int = 104;
const K_RECORD: Int = 106;
const K_CONST: Int = 111;
const K_LET: Int = 128;
const K_WITH: Int = 142;

// ── the fold's leaves ─────────────────────────────────────────────────────
// Every counter is a Σ of ones, so a predicate answers with the number it
// contributes. One law, one shape, no per-counter branch anywhere below.

fn one_if(b: Bool) -> Int = if b { 1 } else { 0 }

fn max_of(a: Int, b: Int) -> Int = if a > b { a } else { b }

// The three nesting depths are Σs of these deltas over the tokens BEFORE the
// one being weighed — which is why the walk applies them last. `(|` and `|)`
// are their own tokens, so the sealed tuple has its own depth and never
// disturbs the paren depth a signature is read at.

fn d_brace(k: Int) -> Int =
   if k == K_LBRACE { 1 } else if k == K_RBRACE { 0 - 1 } else { 0 }

fn d_paren(k: Int) -> Int =
   if k == K_LPAREN { 1 } else if k == K_RPAREN { 0 - 1 } else { 0 }

fn d_pipe(k: Int) -> Int =
   if k == K_LPIPE { 1 } else if k == K_RPIPE { 0 - 1 } else { 0 }

// ── where a token stands ──────────────────────────────────────────────────

// A top-level declaration keyword: `const`, `fn` or `record` at the module's
// own level. The three depths are all zero there and nowhere else those three
// words are spelled.
fn is_top(k: Int, depth: Int, pdepth: Int, tdepth: Int) -> Bool =
   (((k == K_CONST) || (k == K_FN)) || (k == K_RECORD)) &&
   (((depth == 0) && (pdepth == 0)) && (tdepth == 0))

// One field: a `:` inside a record's own body. `in_rec` is what separates a
// record's brace from every other brace at depth 1 — an expression-bodied fn
// whose body IS a record literal (`fn f() -> Span = Span { start: 0 }`) opens
// a depth-1 brace too, and its `:` names an initializer and not a field.
fn field_hit(k: Int, depth: Int, pdepth: Int, tdepth: Int, in_rec: Int) -> Int =
   one_if((k == K_COLON) &&
      ((((depth == 1) && (pdepth == 0)) && (tdepth == 0)) && (in_rec == 1)))

// One parameter: the same law one axis over — a `:` inside a signature's
// parens, at the module's own brace level, outside any sealed tuple.
fn param_hit(k: Int, depth: Int, pdepth: Int, tdepth: Int) -> Int =
   one_if((k == K_COLON) &&
      (((depth == 0) && (pdepth == 1)) && (tdepth == 0)))

// One `List` SPELLING. `List` is an ordinary Ident to the lexer — it is
// stdlib/Types.ck's name, not a keyword (Law 2) — so the comparison is the
// one spelling comparison, `Token::span_is`.
fn list_hit(src: Region, t: Token, k: Int) -> Int =
   one_if((k == K_IDENT) && Token::span_is(src, t.span, "List"::String))

// ── the one law, weighed once ─────────────────────────────────────────────
// Everything above is a leaf; THIS is the law, and it is the only place the
// leaves are put together. `Count::count` walks the whole source and `Ring`
// walks it one block at a time — two walks, and under Law 2 exactly one
// answer to "what does this token contribute". A walk that spelled the law a
// second time would be a walk that can drift from the first, and the drift is
// a SILENT miscount.

fn weigh(src: Region, t: Token, depth: Int, pdepth: Int, tdepth: Int, in_rec: Int) -> Hit {
   let k = Lexer::kind_code(t.kind);
   let top = one_if(is_top(k, depth, pdepth, tdepth));
   Hit {
      tok: one_if(k != K_EOF),
      consts: top * one_if(k == K_CONST),
      fns: top * one_if(k == K_FN),
      records: top * one_if(k == K_RECORD),
      field: field_hit(k, depth, pdepth, tdepth, in_rec),
      param: param_hit(k, depth, pdepth, tdepth),
      binder: one_if(k == K_LET),
      store: one_if(k == K_WITH),
      list: list_hit(src, t, k),
      top: top,
      dbrace: d_brace(k),
      dparen: d_paren(k),
      dpipe: d_pipe(k),
      next_rec: next_in_rec(top, k, in_rec),
   }
}

// ── the per-declaration fold ──────────────────────────────────────────────
// A maximum is over ONE declaration, so it closes where the next declaration
// opens: at a top-level keyword the running counter is weighed against the
// maximum and then reset. The last declaration has no successor to close it —
// `count`'s result expression closes it, and that is the only place a fold
// happens twice.

fn fold_max(top: Int, cur: Int, m: Int) -> Int = if top == 1 { max_of(m, cur) } else { m }

fn fold_reset(top: Int, cur: Int) -> Int = if top == 1 { 0 } else { cur }

// Which brace we are about to be inside. It changes only at a top-level
// keyword: `record` opens a record's fields, `const` and `fn` close them.
fn next_in_rec(top: Int, k: Int, in_rec: Int) -> Int =
   if top == 1 { one_if(k == K_RECORD) } else { in_rec }

// ── the walk ──────────────────────────────────────────────────────────────
// A LOOP and not a recursion: a turn per token is a depth the frame law would
// have to reserve stack for, and there is no such stack. `while<N>` takes an
// integer LITERAL and no const expression (E0124), so 65536 is spelled here
// and `the_walk_bound_is_the_lexers_own_envelope` pins it to
// `Lexer::MAX_SOURCE`.
//
// The bound is the SOURCE envelope and not the token one, and the difference
// is the whole exactness of this pass (Law 4). Each turn consumes at least one
// BYTE — `pos` becomes the token's own `span.end` — so the turns of a walk over
// `len` bytes are at most `len`, and `len` is at most the source envelope the
// caller already refused past (Main.ck: `n >= Lexer::MAX_SOURCE` is code 64).
// The bound therefore cannot be the reason this loop ends; `pos < len` is.
// A walk bounded by the TOKEN envelope would be a walk that can stop early on
// a source it never refused — 65536 bytes lex to more than 16384 tokens the
// moment the source spells short ones — and it would return the truncated
// number as an exact count. A count that is nearly right is the one thing a
// measure pass may never be.
//
// Every counter is a plain Int in the frame: `with mut` over a RECORD-typed
// local does not lower in the bootstrap (probed 2026-08-17, E0760), so the
// state is scalars and the `Counts` plex is composed once, at the end.

fn count(src: Region, len: Int) -> Counts {
   let mut pos: Int = 0;
   let mut depth: Int = 0;
   let mut pdepth: Int = 0;
   let mut tdepth: Int = 0;
   let mut in_rec: Int = 0;
   let mut cur_fields: Int = 0;
   let mut cur_lets: Int = 0;
   let mut cur_params: Int = 0;
   let mut tokens: Int = 0;
   let mut consts: Int = 0;
   let mut fns: Int = 0;
   let mut records: Int = 0;
   let mut fields: Int = 0;
   let mut fields_max: Int = 0;
   let mut lets: Int = 0;
   let mut lets_max: Int = 0;
   let mut params: Int = 0;
   let mut params_max: Int = 0;
   let mut stores: Int = 0;
   let mut lists: Int = 0;
   while<65536> pos < len {
      let t = Lexer::next_token(src, len, pos);
      let w = weigh(src, t, depth, pdepth, tdepth, in_rec);
      tokens with mut tokens + w.tok;
      fields_max with mut fold_max(w.top, cur_fields, fields_max);
      lets_max with mut fold_max(w.top, cur_lets, lets_max);
      params_max with mut fold_max(w.top, cur_params, params_max);
      cur_fields with mut fold_reset(w.top, cur_fields);
      cur_lets with mut fold_reset(w.top, cur_lets);
      cur_params with mut fold_reset(w.top, cur_params);
      consts with mut consts + w.consts;
      fns with mut fns + w.fns;
      records with mut records + w.records;
      in_rec with mut w.next_rec;
      fields with mut fields + w.field;
      cur_fields with mut cur_fields + w.field;
      params with mut params + w.param;
      cur_params with mut cur_params + w.param;
      lets with mut lets + w.binder;
      cur_lets with mut cur_lets + w.binder;
      stores with mut stores + w.store;
      lists with mut lists + w.list;
      depth with mut depth + w.dbrace;
      pdepth with mut pdepth + w.dparen;
      tdepth with mut tdepth + w.dpipe;
      pos with mut t.span.end;
   }
   Counts {
      bytes: len,
      tokens: tokens,
      consts: consts,
      fns: fns,
      records: records,
      fields: fields,
      fields_max: max_of(fields_max, cur_fields),
      lets: lets,
      lets_max: max_of(lets_max, cur_lets),
      params: params,
      params_max: max_of(params_max, cur_params),
      stores: stores,
      lists: lists,
   }
}

// ── cells — the machine's word (Law 3) ────────────────────────────────────

// A cell's source is a literal, so it is a `String<512>` — `Gen::gsrc`'s own
// pattern (Gen.ck:283): the String rep IS the two-word descriptor a Region
// is carved from, and a declared bound is met at the declaration site, so a
// 158-byte source is not a `String<64>`.
fn csrc(s: String<512>) -> Region = Region { offset: s.value.position, size: s.value.len }

fn counts_of(s: String<512>) -> Counts = count(csrc(s), s.value.len::Int)

test fn the_codes_are_the_lexers_own() -> Unit {
   Assert::check(K_IDENT == Lexer::kind_code(TokenKind::Ident), "the ident code is the lexer's");
   Assert::check(K_LBRACE == Lexer::kind_code(TokenKind::LBrace), "and the brace codes");
   Assert::check(K_RBRACE == Lexer::kind_code(TokenKind::RBrace), "both of them");
   Assert::check(K_LPAREN == Lexer::kind_code(TokenKind::LParen), "and the paren codes");
   Assert::check(K_RPAREN == Lexer::kind_code(TokenKind::RParen), "both of them");
   Assert::check(K_LPIPE == Lexer::kind_code(TokenKind::LPipeParen), "and the sealed tuple's own");
   Assert::check(K_RPIPE == Lexer::kind_code(TokenKind::RPipeParen), "both of them");
   Assert::check(K_COLON == Lexer::kind_code(TokenKind::Colon), "the colon a field and a parameter are read by");
   Assert::check(K_EOF == Lexer::kind_code(TokenKind::Eof), "the terminator");
   Assert::check(K_FN == Lexer::kind_code(TokenKind::KwFn), "and every declaration word");
   Assert::check(K_RECORD == Lexer::kind_code(TokenKind::KwRecord), "record");
   Assert::check(K_CONST == Lexer::kind_code(TokenKind::KwConst), "const");
   Assert::check(K_LET == Lexer::kind_code(TokenKind::KwLet), "the binder");
   Assert::check(K_WITH == Lexer::kind_code(TokenKind::KwWith), "and the store");
}

test fn the_walk_bound_is_the_lexers_own_envelope() -> Unit {
   Assert::check(Lexer::MAX_SOURCE == 65536,
      "the integer literal the `while<N>` grammar demands is the source envelope itself");
   // The law that makes that bound EXACT: a turn consumes at least one byte,
   // so a walk over `len` bytes takes at most `len` turns. The densest source
   // there is — every token one byte — takes exactly one turn per byte, and
   // that is the worst case the envelope stands against.
   let dense = counts_of("(((())))"::String<512>);
   Assert::check(dense.tokens == 8 && dense.bytes == 8,
      "eight one-byte tokens over eight bytes: the densest source turns once per byte");
   let sparse = counts_of("fn f() -> Int = 1"::String<512>);
   Assert::check(sparse.tokens < sparse.bytes,
      "and every other source turns fewer times than it has bytes");
}

test fn an_empty_source_counts_nothing() -> Unit {
   let c = counts_of(""::String<512>);
   Assert::check(c.bytes == 0 && c.tokens == 0, "no bytes walked and no token stands before the Eof");
   Assert::check((c.consts == 0 && c.fns == 0) && c.records == 0, "and no declaration of any word");
   Assert::check((c.fields == 0 && c.lets == 0) && (c.params == 0 && c.stores == 0),
      "and nothing that stands inside one");
   Assert::check(c.lists == 0, "and no type is spelled at all");
   Assert::check((c.fields_max == 0 && c.lets_max == 0) && c.params_max == 0,
      "the maximum over nothing is nothing — never a seeded floor");
}

test fn the_walk_covers_every_byte_and_every_token() -> Unit {
   let c = counts_of("fn f() -> Int = 1"::String<512>);
   Assert::check(c.bytes == 17, "the walk covers the source's own seventeen bytes");
   Assert::check(c.bytes == Bytes::str_len("fn f() -> Int = 1"::String),
      "and the bytes it counts are the bytes it was given");
   Assert::check(c.tokens == 8, "eight lexemes stand before the Eof, which is not one of them");
   Assert::check(c.fns == 1 && c.params == 0, "one fn, and its empty parens declare no parameter");
}

test fn a_module_counts_its_declarations_and_nothing_it_lacks() -> Unit {
   let c = counts_of("mod M const A: Int = 1 const B: Int = 2 record R { x: Int, y: Int } fn f(a: Int) -> Int = a fn g(a: Int, b: Int) -> Int { let s = a + b; s } fn h() -> Int = 0"::String<512>);
   Assert::check((c.consts == 2 && c.fns == 3) && c.records == 1,
      "two consts, three fns and one record — exactly what is written");
   Assert::check(c.fields == 2 && c.fields_max == 2, "the one record's two fields, and it is the widest");
   Assert::check(c.lets == 1 && c.lets_max == 1, "one binder, in one body");
   Assert::check(c.params == 3 && c.params_max == 2, "one plus two plus none, and two is the most on any one fn");
   Assert::check(c.stores == 0 && c.lists == 0, "and it stores nothing and spells no List");
   Assert::check(c.bytes == 158, "over the whole of its source");
}

test fn the_maxima_are_the_widest_declaration_whichever_it_stands() -> Unit {
   let c = counts_of("fn f(a: Int) -> Int = a fn g(a: Int, b: Int, c: Int) -> Int { let x = a; let y = b; x + y }"::String<512>);
   Assert::check(c.fns == 2 && c.params == 4, "two fns declaring four parameters between them");
   Assert::check(c.params_max == 3, "and the wider of the two is the maximum");
   Assert::check(c.lets == 2 && c.lets_max == 2, "both binders stand in the one body, so it is also the most");
   let d = counts_of("fn g(a: Int, b: Int, c: Int) -> Int = a fn f(x: Int) -> Int = x"::String<512>);
   Assert::check(d.params == 4 && d.params_max == 3,
      "the same two fns the other way round: a maximum is a maximum, not the last one seen");
   Assert::check(d.lets == 0 && d.lets_max == 0, "and neither body binds anything");
}

test fn the_widest_record_is_the_field_maximum() -> Unit {
   let c = counts_of("record A { p: Int } record B { p: Int, q: Int, r: Int }"::String<512>);
   Assert::check(c.records == 2 && c.fields == 4, "two records, four fields summed");
   Assert::check(c.fields_max == 3, "and the widest single record is three");
   let d = counts_of("record B { p: Int, q: Int, r: Int } record A { p: Int }"::String<512>);
   Assert::check(d.records == 2 && d.fields == 4, "the same two the other way round");
   Assert::check(d.fields_max == 3, "and the maximum does not move with the order");
}

test fn a_keyword_in_trivia_or_in_a_string_declares_nothing() -> Unit {
   let c = counts_of("// fn f() const A record R\nfn g() -> Int = 1"::String<512>);
   Assert::check((c.fns == 1 && c.consts == 0) && c.records == 0,
      "the commented words are trivia the lexer never hands over");
   Assert::check(c.tokens == 8, "and the eight tokens counted are the eight past the comment");
   let d = counts_of("const S: String = \"fn record const let with List\""::String<512>);
   Assert::check(d.consts == 1 && d.tokens == 6, "one const, and the whole quoted run is ONE token");
   Assert::check((d.fns == 0 && d.records == 0) && (d.lets == 0 && d.stores == 0),
      "nothing the quoted bytes spell is a declaration");
   Assert::check(d.lists == 0, "nor a type spelling");
   Assert::check(d.fields == 0 && d.params == 0,
      "and a const's own type colon is neither a field nor a parameter");
}

test fn a_store_is_counted_where_it_stands_and_a_brace_is_not_a_record() -> Unit {
   let c = counts_of("fn f() -> Int { let mut n: Int = 0; n with mut n + 1; n with mut n + 2; n }"::String<512>);
   Assert::check(c.stores == 2, "two `with` statements, two stores");
   Assert::check(c.lets == 1 && c.lets_max == 1, "one binder — `let mut` is one binder, not two");
   Assert::check(c.fields == 0, "and a binder's own type colon inside a body is no field");
   let d = counts_of("fn f() -> Span = Span { start: 0, end: 0 }"::String<512>);
   Assert::check(d.records == 0 && d.fields == 0,
      "an expression-bodied fn opens a depth-1 brace that declares no record and no field");
   Assert::check(d.fns == 1 && d.stores == 0, "it is one fn and it stores nothing");
}

test fn a_list_spelling_is_counted_every_time_it_is_spelled() -> Unit {
   let c = counts_of("record R { xs: List<Int, 4>, ys: List<Int, 4> } fn f(zs: List<Int, 8>) -> Int = 0"::String<512>);
   Assert::check(c.lists == 3, "three spellings — two of them the SAME instantiation, and both counted");
   Assert::check(c.records == 1 && c.fields == 2, "the record's two fields carry two of them");
   Assert::check(c.fns == 1 && c.params == 1, "and the fn's one parameter the third");
   Assert::check(c.fields_max == 2 && c.params_max == 1, "each maximum over its own one declaration");
}

test fn a_sealed_tuple_inside_a_signature_declares_no_extra_parameter() -> Unit {
   let c = counts_of("fn f(p: (| a: Int, b: Int |)) -> Int = 0"::String<512>);
   Assert::check(c.fns == 1, "one fn");
   Assert::check(c.params == 1 && c.params_max == 1,
      "ONE parameter: the sealed tuple carries its own depth, so its members are not the signature's");
   Assert::check(c.fields == 0, "and a sealed tuple's members are not a record's fields either");
}
