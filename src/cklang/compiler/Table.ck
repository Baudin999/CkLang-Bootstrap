mod Table

// The coherence table — one registry, one uniqueness law, one row per name.
// Declarations and the module's whole doc are Table.ckh's; this file holds
// bodies and cells (Law 2: one declaration, and the header is where it
// stands).
//
// The roster, the declared widths and the `fit` law used to be Eval's. They
// are the table's SEEDED ROWS — every scalar spelling is a name the compiler
// knows before a program exists — so they moved here whole, and no second
// spelling of any of them survives.
//
//     1  i64 / Int      5  u8            9  byte
//     2  i8             6  u16 / Size   11  Bool
//     3  i16            7  u32          12  bit
//     4  i32                            13  Char
//
// Two holes, both deliberate. 8 WAS u64, struck from the roster: the fold
// word is the checked i64, so a shipped u64 would admit only half its
// declared range, and under-cover is as wrong as over-cover (Law 4) — it
// returns with the wide-word slice that folds it exactly. 10 is reserved
// for usize, the Floor-facing alias of the same wide word, outside this
// roster for the same reason.
//
// The floats (f8 f16 f32 f64) are NOT on this roster: the fold word is the
// checked i64 and a float has no exact fold in it. They are a later slice's
// and refuse here as any non-scalar word does, with -1.
//
// Grouped by spelling length, the arrangement Lexer::ident_kind uses, so
// every `else if` chain stays inside the grammar's own {0,16} chain bound.

fn ty2(src: Region, sp: Span) -> Int {
   if Token::span_is(src, sp, "i8"::String) { 2 }
   else if Token::span_is(src, sp, "u8"::String) { 5 }
   else { 0 - 1 }
}

fn ty3(src: Region, sp: Span) -> Int {
   if Token::span_is(src, sp, "Int"::String) { 1 }
   else if Token::span_is(src, sp, "i64"::String) { 1 }
   else if Token::span_is(src, sp, "i16"::String) { 3 }
   else if Token::span_is(src, sp, "i32"::String) { 4 }
   else if Token::span_is(src, sp, "u16"::String) { 6 }
   else if Token::span_is(src, sp, "u32"::String) { 7 }
   else if Token::span_is(src, sp, "bit"::String) { 12 }
   else { 0 - 1 }
}

fn ty4(src: Region, sp: Span) -> Int {
   if Token::span_is(src, sp, "Size"::String) { 6 }
   else if Token::span_is(src, sp, "Bool"::String) { 11 }
   else if Token::span_is(src, sp, "byte"::String) { 9 }
   else if Token::span_is(src, sp, "Char"::String) { 13 }
   else { 0 - 1 }
}

fn scalar_of(src: Region, sp: Span) -> Int {
   let n = sp.end - sp.start;
   if n == 2 { ty2(src, sp) }
   else if n == 3 { ty3(src, sp) }
   else if n == 4 { ty4(src, sp) }
   else { 0 - 1 }
}

fn scalar_code(src: Region, t: Token) -> Int {
   if Lexer::kind_code(t.kind) != 1 { 0 - 1 } else { scalar_of(src, t.span) }
}

// ── the declared widths ───────────────────────────────────────────────────
// (min, max, size) per code, each read off the leaf's own row in
// stdlib/Floor.ckh (`newtype <t> { size: N, signed: S, float: false }`,
// lines 24..42): a signed leaf spans -2^(N-1) .. 2^(N-1)-1, an unsigned leaf
// spans 0 .. 2^N-1, and `size` IS N. Negative bounds are spelled `(0 - x)` —
// the house rule.
//
// SCAFFOLDING WITH A RETIREMENT CONDITION: this table RESTATES numbers the
// language already declares — the compiler does not read them, because its
// accepted language holds no newtype declarations yet. The table dies the
// day the records/newtype vertical lets this module read Floor.ck's own
// `{ size, signed }` blocks and compute these spans from the declared
// numbers (Law 1's deep form). Until then, any edit here that does not
// match Floor.ckh byte-for-byte in meaning is a defect, not a choice.

// 8 is not a number here because 8 is struck with u64 — see the roster.
fn is_number(code: Int) -> Bool = ((code >= 1) && (code <= 7)) || ((code == 9) || (code == 12))

fn ty_min(code: Int) -> Int {
   if code == 1 { MIN_INT }               // i64  size 64 signed → -2^63
   else if code == 2 { 0 - 128 }          // i8   size  8 signed → -2^7
   else if code == 3 { 0 - 32768 }        // i16  size 16 signed → -2^15
   else if code == 4 { 0 - 2147483648 }   // i32  size 32 signed → -2^31
   else { 0 }                             // every unsigned leaf: u8 u16 u32 byte bit
}

fn ty_max(code: Int) -> Int {
   if code == 1 { MAX_INT }               // i64  size 64 signed   → 2^63-1
   else if code == 2 { 127 }              // i8   size  8 signed   → 2^7-1
   else if code == 3 { 32767 }            // i16  size 16 signed   → 2^15-1
   else if code == 4 { 2147483647 }       // i32  size 32 signed   → 2^31-1
   else if code == 5 { 255 }              // u8   size  8 unsigned → 2^8-1
   else if code == 6 { 65535 }            // u16  size 16 unsigned → 2^16-1
   else if code == 7 { 4294967295 }       // u32  size 32 unsigned → 2^32-1
   else if code == 9 { 255 }              // byte size  8 unsigned → 2^8-1; u8's NUMBERS,
                                          //      its own identity (Law 2)
   else if code == 12 { 1 }               // bit  size  1 unsigned → 2^1-1
   else { 0 - 1 }                         // not a NUMBER: an empty range, nothing fits
}

// The `size:` field of the leaf's own row, in bits. Bool, bit and Char carry
// widths too — they are declared types with declared sizes, and only the
// NUMBER class has a min/max.
fn ty_size(code: Int) -> Int {
   if code == 1 { 64 }                    // i64
   else if code == 2 { 8 }                // i8
   else if code == 3 { 16 }               // i16
   else if code == 4 { 32 }               // i32
   else if code == 5 { 8 }                // u8
   else if code == 6 { 16 }               // u16
   else if code == 7 { 32 }               // u32
   else if code == 9 { 8 }                // byte
   else if code == 11 { 8 }               // Bool
   else if code == 12 { 1 }               // bit
   else if code == 13 { 32 }              // Char
   else { 0 }                             // off the roster: no declared width
}

// The declared width, met by the value at the DECLARATION site — both
// directions, no slack (Law 4).
fn fit_ok(code: Int, v: Int) -> Bool = (v >= ty_min(code)) && (v <= ty_max(code))

// ── the rows ──────────────────────────────────────────────────────────────

fn nil_span() -> Span = Span { start: 0, end: 0 }

fn no_entry() -> Entry = Entry { kind: 0, name: nil_span(), code: 0 - 1, size: 0, at: 0 - 1 }

fn empty_table() -> Table =
   Table {
      n: 0,
      e0: no_entry(), e1: no_entry(), e2: no_entry(), e3: no_entry(),
      e4: no_entry(), e5: no_entry(), e6: no_entry(), e7: no_entry(),
      e8: no_entry(), e9: no_entry(), e10: no_entry(), e11: no_entry(),
      e12: no_entry(), e13: no_entry(), e14: no_entry(), e15: no_entry(),
      e16: no_entry(), e17: no_entry(), e18: no_entry(), e19: no_entry(),
   }

fn const_row(name: Span, code: Int, init: Int) -> Entry =
   Entry { kind: 2, name: name, code: code, size: ty_size(code), at: init }

// A fn's declared return is `Int` — the whole accepted shape's return — so
// its row's code is 1 and its width the fold word's own.
fn fn_row(name: Span, body: Int) -> Entry =
   Entry { kind: 3, name: name, code: 1, size: ty_size(1), at: body }

// A record's own type is the row: no roster spelling names it, so its code
// is 0 — the one number `scalar_of` never returns and `no_entry` never
// carries. Its width is the Σ-layout law's total, computed by the caller
// that read the field list, and `at` is where that list stands.
fn record_row(name: Span, size: Int, fields: Int) -> Entry =
   Entry { kind: 4, name: name, code: 0, size: size, at: fields }

// A seeded scalar row is a CONSTANT: computed where it is asked, never
// stored, because the roster is a number the compiler computes from its own
// source (CLAUDE.md §1 — what the finished language makes a constant).
fn seed_row(src: Region, sp: Span) -> Entry {
   let c = scalar_of(src, sp);
   if c < 0 { no_entry() } else { Entry { kind: 1, name: sp, code: c, size: ty_size(c), at: 0 - 1 } }
}

fn pick_entry(i: Int, w: Int, nv: Entry, ov: Entry) -> Entry = if i == w { nv } else { ov }

// The table with one more row. Slot `t.n` takes it; every other slot is
// carried unchanged. Nothing allocates: the result is a value the caller's
// frame already holds room for, exactly as `Eval::bind`'s frame is.
fn add_row(t: Table, e: Entry) -> Table =
   Table {
      n: t.n + 1,
      e0: pick_entry(t.n, 0, e, t.e0), e1: pick_entry(t.n, 1, e, t.e1),
      e2: pick_entry(t.n, 2, e, t.e2), e3: pick_entry(t.n, 3, e, t.e3),
      e4: pick_entry(t.n, 4, e, t.e4), e5: pick_entry(t.n, 5, e, t.e5),
      e6: pick_entry(t.n, 6, e, t.e6), e7: pick_entry(t.n, 7, e, t.e7),
      e8: pick_entry(t.n, 8, e, t.e8), e9: pick_entry(t.n, 9, e, t.e9),
      e10: pick_entry(t.n, 10, e, t.e10), e11: pick_entry(t.n, 11, e, t.e11),
      e12: pick_entry(t.n, 12, e, t.e12), e13: pick_entry(t.n, 13, e, t.e13),
      e14: pick_entry(t.n, 14, e, t.e14), e15: pick_entry(t.n, 15, e, t.e15),
      e16: pick_entry(t.n, 16, e, t.e16), e17: pick_entry(t.n, 17, e, t.e17),
      e18: pick_entry(t.n, 18, e, t.e18), e19: pick_entry(t.n, 19, e, t.e19),
   }

fn row_of(t: Table, i: Int) -> Entry {
   if i >= t.n { no_entry() }
   else if i == 0 { t.e0 }
   else if i == 1 { t.e1 }
   else if i == 2 { t.e2 }
   else if i == 3 { t.e3 }
   else if i == 4 { t.e4 }
   else if i == 5 { t.e5 }
   else if i == 6 { t.e6 }
   else if i == 7 { t.e7 }
   else if i == 8 { t.e8 }
   else if i == 9 { t.e9 }
   else if i == 10 { t.e10 }
   else if i == 11 { t.e11 }
   else if i == 12 { t.e12 }
   else if i == 13 { t.e13 }
   else if i == 14 { t.e14 }
   else if i == 15 { t.e15 }
   else if i == 16 { t.e16 }
   else if i == 17 { t.e17 }
   else if i == 18 { t.e18 }
   else { t.e19 }
}

// ── the one lookup ────────────────────────────────────────────────────────
// The seeded scalar rows answer first: they exist before any program does,
// and the duplicate law makes a registered row that spells one impossible,
// so the order is an order of EXISTENCE, never a precedence rule.
//
// rec<20>: MAX_ROWS bounds the registered rows, and `n` is never past it —
// `insert` refuses a twenty-first before `add_row` runs.
fn rec<20> index_named(src: Region, t: Table, sp: Span, i: Int) -> Int {
   if i >= t.n { 0 - 1 }
   else {
      let e = row_of(t, i);
      if Token::span_eq(src, sp.start, sp.end, e.name.start, e.name.end) { i }
      else { index_named(src, t, sp, i + 1) }
   }
}

fn index_of(src: Region, t: Table, sp: Span) -> Int = index_named(src, t, sp, 0)

fn row_named(src: Region, t: Table, sp: Span, i: Int) -> Entry {
   let k = index_named(src, t, sp, i);
   if k < 0 { no_entry() } else { row_of(t, k) }
}

fn lookup(src: Region, t: Table, sp: Span) -> Entry {
   let s = seed_row(src, sp);
   if s.kind != 0 { s } else { row_named(src, t, sp, 0) }
}

fn has(src: Region, t: Table, sp: Span) -> Bool = lookup(src, t, sp).kind != 0

// One registration. A name that already has a row is err 9 — the duplicate
// law, and the only law this registry has. A row past MAX_ROWS is err 1, a
// DEFENSIVE refusal no accepted program reaches: Recognize's pass 1 refuses
// a ninth const (err 7), a ninth fn (err 12) and a fifth record (err 16)
// before any registration runs, so the twenty fields are exactly the
// declarations the shape admits.
fn insert(src: Region, t: Table, e: Entry) -> Reg {
   if has(src, t, e.name) { Reg { err: 9, tb: t } }
   else if t.n >= MAX_ROWS { Reg { err: 1, tb: t } }
   else { Reg { err: 0, tb: add_row(t, e) } }
}

// ── tests — the machine's word (Law 3) ────────────────────────────────────

// The type code one ascription word spells. This roster moved here from
// Eval whole, and its cell moved with it — one law, one place.
fn code_of(s: String) -> Int =
   scalar_code(Bytes::of_str(s), Lexer::next_token(Bytes::of_str(s), Bytes::str_len(s), 0))

test fn the_scalar_roster_names_every_spelling_and_nothing_else() -> Unit {
   Assert::check(code_of("Int"::String) == 1 && code_of("i64"::String) == 1, "Int and i64 are code 1");
   Assert::check(code_of("i8"::String) == 2 && code_of("i16"::String) == 3, "i8 is 2, i16 is 3");
   Assert::check(code_of("i32"::String) == 4 && code_of("u8"::String) == 5, "i32 is 4, u8 is 5");
   Assert::check(code_of("u16"::String) == 6 && code_of("Size"::String) == 6, "u16 and Size are code 6");
   Assert::check(code_of("u32"::String) == 7 && code_of("u64"::String) == (0 - 1), "u32 is 7; u64 is struck until the word can spell it");
   Assert::check(code_of("byte"::String) == 9 && code_of("Bool"::String) == 11, "byte is 9, Bool is 11");
   Assert::check(code_of("bit"::String) == 12 && code_of("Char"::String) == 13, "bit is 12, Char is 13");
   Assert::check(code_of("Foo"::String) == (0 - 1), "a word off the roster is not a scalar type");
   Assert::check(code_of("f64"::String) == (0 - 1), "a float is a later slice's, not this roster's");
   Assert::check(code_of("42"::String) == (0 - 1), "a non-Ident token is not a type word either");
   Assert::check(code_of("usize"::String) == (0 - 1), "usize is reserved beside the struck u64");
}

test fn a_declared_width_is_the_leafs_own_size_field() -> Unit {
   Assert::check(ty_size(1) == 64 && ty_size(4) == 32, "i64 and i32 read Floor.ckh's `size:`");
   Assert::check(ty_size(12) == 1, "`bit` is ONE bit — a byte count would round it up");
   Assert::check(ty_size(11) == 8 && ty_size(13) == 32, "Bool is 8 and Char is 32");
   Assert::check(ty_size(0 - 1) == 0 && ty_size(8) == 0, "an off-roster code has no declared width");
}

test fn the_table_holds_exactly_the_declaration_envelope() -> Unit {
   Assert::check(MAX_ROWS == 20, "twenty fields, twenty rows");
   Assert::check(MAX_ROWS == (MAX_CONSTS + MAX_FNS) + MAX_RECORDS,
      "the capacity IS the shape's own caps, summed");
   Assert::check(MAX_FIELDS == 4, "a record declares at most four fields");
}

// Twenty rows land and are read back; a twenty-first is the defensive
// refusal. Both directions: the filled table answers every name it took, and
// answers nothing for a name it did not.
fn rec<21> fill(src: Region, t: Table, k: Int) -> Table {
   if k >= 20 { t }
   else { fill(src, insert(src, t, const_row(Span { start: k, end: k + 1 }, 1, k)).tb, k + 1) }
}

test fn twenty_rows_land_and_a_twenty_first_refuses() -> Unit {
   let src = Bytes::of_str("abcdefghijklmnopqrstu"::String);
   let full = fill(src, empty_table(), 0);
   let over = insert(src, full, const_row(Span { start: 20, end: 21 }, 1, 99));
   Assert::check(full.n == 20, "every row of the envelope landed");
   Assert::check(row_of(full, 0).at == 0 && row_of(full, 19).at == 19,
      "the first and the last row read back their own positions");
   Assert::check(over.err == 1 && over.tb.n == 20,
      "a twenty-first is refused and the twenty are untouched");
   Assert::check(lookup(src, full, Span { start: 20, end: 21 }).kind == 0,
      "a name no row spells is the absence");
}

// A record is a row of the SAME registry under the SAME uniqueness law, and
// its index is what a frame binding carries when its value is a record.
test fn a_record_row_carries_its_layout_total_and_where_its_fields_stand() -> Unit {
   let src = Bytes::of_str("P Q"::String);
   let r = insert(src, empty_table(), record_row(Span { start: 0, end: 1 }, 128, 7));
   let e = lookup(src, r.tb, Span { start: 0, end: 1 });
   Assert::check(r.err == 0 && r.tb.n == 1, "a record name takes one row");
   Assert::check(e.kind == 4 && e.code == 0,
      "kind 4, and no scalar spelling names a record's type");
   Assert::check(e.size == 128 && e.at == 7,
      "the row carries the Σ-layout total and WHERE the field list stands");
   Assert::check(index_of(src, r.tb, Span { start: 0, end: 1 }) == 0,
      "a registered row answers with its index");
   Assert::check(index_of(src, r.tb, Span { start: 2, end: 3 }) == (0 - 1),
      "a name no row spells has no index");
   Assert::check(index_of(src, r.tb, Span { start: 0, end: 0 }) == (0 - 1),
      "a seeded scalar row is computed, never stored, so it has no index either");
}

test fn a_record_may_not_respell_any_other_name() -> Unit {
   let src = Bytes::of_str("A Int A"::String);
   let c = insert(src, empty_table(), const_row(Span { start: 0, end: 1 }, 1, 0));
   let clash = insert(src, c.tb, record_row(Span { start: 6, end: 7 }, 64, 9));
   let leaf = insert(src, empty_table(), record_row(Span { start: 2, end: 5 }, 64, 9));
   Assert::check(clash.err == 9 && clash.tb.n == 1,
      "a record respelling a const is the duplicate law");
   Assert::check(leaf.err == 9 && leaf.tb.n == 0,
      "a record named `Int` is a second spelling of the i64 row");
}

test fn a_second_spelling_of_a_name_refuses() -> Unit {
   let src = Bytes::of_str("A A B"::String);
   let one = insert(src, empty_table(), const_row(Span { start: 0, end: 1 }, 1, 0));
   let two = insert(src, one.tb, const_row(Span { start: 2, end: 3 }, 5, 2));
   let other = insert(src, one.tb, fn_row(Span { start: 4, end: 5 }, 4));
   Assert::check(one.err == 0 && one.tb.n == 1, "the first spelling takes the row");
   Assert::check(two.err == 9 && two.tb.n == 1, "the second spelling of `A` is the duplicate law");
   Assert::check(other.err == 0 && other.tb.n == 2, "a different name is not the same name");
}

test fn a_const_may_not_respell_a_scalar_leaf() -> Unit {
   let src = Bytes::of_str("Int x"::String);
   let clash = insert(src, empty_table(), const_row(Span { start: 0, end: 3 }, 1, 0));
   let free = insert(src, empty_table(), const_row(Span { start: 4, end: 5 }, 1, 0));
   Assert::check(clash.err == 9 && clash.tb.n == 0,
      "the table is BORN with `Int` in it — a const named `Int` is a second spelling");
   Assert::check(free.err == 0 && free.tb.n == 1, "an ordinary name is free");
}

test fn a_seeded_row_answers_before_any_registration() -> Unit {
   let src = Bytes::of_str("Char q"::String);
   let seeded = lookup(src, empty_table(), Span { start: 0, end: 4 });
   let unknown = lookup(src, empty_table(), Span { start: 5, end: 6 });
   Assert::check((seeded.kind == 1 && seeded.code == 13) && (seeded.size == 32),
      "the empty table already knows `Char`, its code and its width");
   Assert::check(seeded.at == (0 - 1), "a seeded row stands nowhere in THIS program's source");
   Assert::check(unknown.kind == 0, "and knows nothing else");
}

test fn a_row_carries_its_kind_its_code_and_its_width() -> Unit {
   let src = Bytes::of_str("A f"::String);
   let c = insert(src, empty_table(), const_row(Span { start: 0, end: 1 }, 5, 7));
   let f = insert(src, c.tb, fn_row(Span { start: 2, end: 3 }, 11));
   let cr = lookup(src, f.tb, Span { start: 0, end: 1 });
   let fr = lookup(src, f.tb, Span { start: 2, end: 3 });
   Assert::check((cr.kind == 2 && cr.code == 5) && (cr.size == 8 && cr.at == 7),
      "a const row is its declared type, its width and its initializer");
   Assert::check((fr.kind == 3 && fr.code == 1) && (fr.size == 64 && fr.at == 11),
      "a fn row is the declared Int return and its body");
}
