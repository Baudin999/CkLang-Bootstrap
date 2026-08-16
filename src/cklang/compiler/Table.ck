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
// Holes in the SPELLING, not in the widths: 10 answers `ty_size` with 64,
// because the list descriptor is two usize words and a width is not a
// spelling. `usize` stays unspellable as a declared type — nothing here
// admits it, and the roster cell pins that — while the number it declares
// is read exactly once, by `desc_bits`.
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
   else if code == 10 { 64 }              // usize — `type usize = u64` (Floor.ckh:45)
                                          //         reading `newtype u64 { size: 64 }`
                                          //         (Floor.ckh:32): one alias, one width
   else if code == 11 { 8 }               // Bool
   else if code == 12 { 1 }               // bit
   else if code == 13 { 32 }              // Char
   else { 0 }                             // off the roster: no declared width
}

// A list VALUE is the two-word descriptor stdlib/Types.ck:104 declares —
// `(| position: usize, len: usize |)`, the same two words `String` carries.
// The element type and the bound are compile-time only: they fix the stride
// and the reservation, never the width of the value. Spelled once, here.
fn desc_bits() -> Int = 2 * ty_size(10)

// The declared width, met by the value at the DECLARATION site — both
// directions, no slack (Law 4).
fn fit_ok(code: Int, v: Int) -> Bool = (v >= ty_min(code)) && (v <= ty_max(code))

// ── the rows ──────────────────────────────────────────────────────────────

fn nil_span() -> Span = Span { start: 0, end: 0 }

// `erow: -1, n: 0` on every row that is not a list: the absence of an
// element and the absence of a bound, the same two numbers `no_entry`
// carries, so no kind reads another kind's field and finds a plausible
// number there (Law 4 — exact both directions).
fn no_entry() -> Entry =
   Entry { kind: 0, name: nil_span(), code: 0 - 1, size: 0, at: 0 - 1, erow: 0 - 1, n: 0 }

fn empty_table() -> Table =
   Table {
      n: 0,
      e0: no_entry(), e1: no_entry(), e2: no_entry(), e3: no_entry(),
      e4: no_entry(), e5: no_entry(), e6: no_entry(), e7: no_entry(),
      e8: no_entry(), e9: no_entry(), e10: no_entry(), e11: no_entry(),
      e12: no_entry(), e13: no_entry(), e14: no_entry(), e15: no_entry(),
      e16: no_entry(), e17: no_entry(), e18: no_entry(), e19: no_entry(),
      e20: no_entry(), e21: no_entry(), e22: no_entry(), e23: no_entry(),
   }

fn const_row(name: Span, code: Int, init: Int) -> Entry =
   Entry { kind: 2, name: name, code: code, size: ty_size(code), at: init, erow: 0 - 1, n: 0 }

// A fn's declared return is `Int` — the whole accepted shape's return — so
// its row's code is 1 and its width the fold word's own.
fn fn_row(name: Span, body: Int) -> Entry =
   Entry { kind: 3, name: name, code: 1, size: ty_size(1), at: body, erow: 0 - 1, n: 0 }

// A record's own type is the row: no roster spelling names it, so its code
// is 0 — the one number `scalar_of` never returns and `no_entry` never
// carries. Its width is the Σ-layout law's total, computed by the caller
// that read the field list, and `at` is where that list stands.
fn record_row(name: Span, size: Int, fields: Int) -> Entry =
   Entry { kind: 4, name: name, code: 0, size: size, at: fields, erow: 0 - 1, n: 0 }

// A seeded scalar row is a CONSTANT: computed where it is asked, never
// stored, because the roster is a number the compiler computes from its own
// source (CLAUDE.md §1 — what the finished language makes a constant).
fn seed_row(src: Region, sp: Span) -> Entry {
   let c = scalar_of(src, sp);
   if c < 0 { no_entry() }
   else {
      Entry { kind: 1, name: sp, code: c, size: ty_size(c), at: 0 - 1, erow: 0 - 1, n: 0 }
   }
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
      e20: pick_entry(t.n, 20, e, t.e20), e21: pick_entry(t.n, 21, e, t.e21),
      e22: pick_entry(t.n, 22, e, t.e22), e23: pick_entry(t.n, 23, e, t.e23),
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
   else if i == 19 { t.e19 }
   else if i == 20 { t.e20 }
   else if i == 21 { t.e21 }
   else if i == 22 { t.e22 }
   else { t.e23 }
}

// ── the list instantiation ────────────────────────────────────────────────
// One row per distinct `List<T, N>`, and the row IS the type — code 0, the
// number no roster spelling returns, exactly as a record's. `at` is -1 for
// the seeded row's own reason: the declaration this row reads is
// stdlib/Types.ck's, not this program's. And it carries NO NAME: its
// identity is `(erow, n)`, which is why `is_named` steps the name walk over
// it and why registering it twice registers it once.
//
// A row is what forces registration at all. Every number below is computed
// where it is asked, as a seeded row's is — but a frame binding carries a
// ROW INDEX (Eval::Slots.r, Lower::GSlots.r), and a row computed where it is
// asked has no index to carry.
fn list_row(erow: Int, n: Int) -> Entry =
   Entry { kind: 5, name: nil_span(), code: 0, size: desc_bits(), at: 0 - 1, erow: erow, n: n }

// Three numbers, none of them stored: the row carries `(erow, n)` and every
// address follows from them, exactly as a seeded scalar row's width follows
// from the roster. Storing a stride would be a second place for one number
// to live.

// The stride is the ELEMENT's declared width — Eval::field_w's law, one axis
// over: a field reads its own type's width to place the next field, and an
// element reads its own type's width to place the next element. `erow` -1 is
// the `Int` leaf, so the leaf's roster row answers; any other `erow` is a
// registered record row, and its `size` is the Σ-layout total it carries.
fn list_stride(t: Table, e: Entry) -> Int =
   if e.erow < 0 { ty_size(1) } else { row_of(t, e.erow).size }

// The whole bound is reserved, always: `N` is a maximum and not a length
// (docs/values.md), so every index in `0..N-1` is a position the compiler
// has already computed — Law 1's number, in bits.
fn list_res(t: Table, e: Entry) -> Int = list_stride(t, e) * e.n

// The Σ-offset law's uniform case: every element is the same width, so the
// sum of the widths standing before element `i` is stride × i.
fn list_off(t: Table, e: Entry, i: Int) -> Int = list_stride(t, e) * i

// ── the one lookup ────────────────────────────────────────────────────────
// The seeded scalar rows answer first: they exist before any program does,
// and the duplicate law makes a registered row that spells one impossible,
// so the order is an order of EXISTENCE, never a precedence rule.

// A list row is STRUCTURAL — it is `(erow, n)`, and nothing spells it — so
// the name walk steps over it. Its `name` is the nil span, and a nil span
// compares equal to another nil span, which is exactly the phantom this
// answer refuses. One line, one law, no per-kind branch anywhere else.
fn is_named(kind: Int) -> Bool = kind != 5

// rec<24>: MAX_ROWS bounds the registered rows, and `n` is never past it —
// `insert` refuses a twenty-fifth before `add_row` runs.
fn rec<24> index_named(src: Region, t: Table, sp: Span, i: Int) -> Int {
   if i >= t.n { 0 - 1 }
   else {
      let e = row_of(t, i);
      if is_named(e.kind) && Token::span_eq(src, sp.start, sp.end, e.name.start, e.name.end) { i }
      else { index_named(src, t, sp, i + 1) }
   }
}

// The same walk, over the same rows, by the numbers a list row carries
// instead of the name it does not. rec<24> for the same reason.
fn rec<24> index_list(t: Table, erow: Int, n: Int, i: Int) -> Int {
   if i >= t.n { 0 - 1 }
   else {
      let e = row_of(t, i);
      if ((e.kind == 5) && (e.erow == erow)) && (e.n == n) { i }
      else { index_list(t, erow, n, i + 1) }
   }
}

fn list_index(t: Table, erow: Int, n: Int) -> Int = index_list(t, erow, n, 0)

// Monomorphisation, and the ONE place an instantiation becomes a row. A
// spelling of an instantiation already registered is that same row: err 0,
// the table unchanged. This is not an exemption from the duplicate law — a
// list row has no name, so there is no second spelling of a NAME to refuse,
// and `List<Int,4>` written in four functions is one type either way. A row
// past MAX_ROWS is err 1, the same defensive refusal `insert` carries: pass
// 1 refuses a fifth distinct instantiation (err 19) before this runs.
fn list_insert(t: Table, erow: Int, n: Int) -> Reg {
   if index_list(t, erow, n, 0) >= 0 { Reg { err: 0, tb: t } }
   else if t.n >= MAX_ROWS { Reg { err: 1, tb: t } }
   else { Reg { err: 0, tb: add_row(t, list_row(erow, n)) } }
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
// a ninth const (err 7), a ninth fn (err 12), a fifth record (err 16) and a
// fifth list instantiation (err 19) before any registration runs, so the
// twenty-four fields are exactly the declarations the shape admits.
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
   Assert::check(ty_size(10) == 64, "usize is u64 (Floor.ckh) — unspellable, and still 64 bits wide");
   Assert::check(desc_bits() == 128, "a list value is two usize words, Types.ck's own descriptor");
}

test fn the_table_holds_exactly_the_declaration_envelope() -> Unit {
   Assert::check(MAX_ROWS == 24, "twenty-four fields, twenty-four rows");
   Assert::check(MAX_ROWS == ((MAX_CONSTS + MAX_FNS) + MAX_RECORDS) + MAX_LISTS,
      "the capacity IS the shape's own caps, summed — an instantiation is a row like any other");
   Assert::check(MAX_FIELDS == 4, "a record declares at most four fields");
   Assert::check(MAX_LIST_N == 16, "and a list declares a bound of at most sixteen elements");
}

// Twenty-four rows land and are read back; a twenty-fifth is the defensive
// refusal. Both directions: the filled table answers every name it took, and
// answers nothing for a name it did not.
fn rec<25> fill(src: Region, t: Table, k: Int) -> Table {
   if k >= 24 { t }
   else { fill(src, insert(src, t, const_row(Span { start: k, end: k + 1 }, 1, k)).tb, k + 1) }
}

test fn twenty_four_rows_land_and_a_twenty_fifth_refuses() -> Unit {
   let src = Bytes::of_str("abcdefghijklmnopqrstuvwxy"::String);
   let full = fill(src, empty_table(), 0);
   let over = insert(src, full, const_row(Span { start: 24, end: 25 }, 1, 99));
   Assert::check(full.n == 24, "every row of the envelope landed");
   Assert::check(row_of(full, 0).at == 0 && row_of(full, 23).at == 23,
      "the first and the last row read back their own positions");
   Assert::check(over.err == 1 && over.tb.n == 24,
      "a twenty-fifth is refused and the twenty-four are untouched");
   Assert::check(lookup(src, full, Span { start: 24, end: 25 }).kind == 0,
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

// A list row is the record row's twin one axis over: the record row carries
// its Σ-total and WHERE its fields stand, the list row carries its element
// and its bound and every address follows.
test fn a_list_row_carries_its_stride_and_its_reservation() -> Unit {
   let src = Bytes::of_str("P"::String);
   let ls = list_insert(empty_table(), 0 - 1, 4);
   let e = row_of(ls.tb, list_index(ls.tb, 0 - 1, 4));
   Assert::check((e.kind == 5 && e.code == 0) && e.at == (0 - 1),
      "kind 5, no scalar names it, and the declaration it reads is Types.ck's");
   Assert::check(e.size == 128,
      "the VALUE is the two-word descriptor — never the reservation");
   Assert::check(list_stride(ls.tb, e) == 64 && list_res(ls.tb, e) == 256,
      "an Int element strides its own declared width; four of them reserve 256 bits");
   Assert::check(list_off(ls.tb, e, 0) == 0 && list_off(ls.tb, e, 2) == 128,
      "and an element stands at stride × i, the Σ-offset law's uniform case");
   let r = insert(src, empty_table(), record_row(Span { start: 0, end: 1 }, 128, 7));
   let rl = list_insert(r.tb, 0, 4);
   let re = row_of(rl.tb, list_index(rl.tb, 0, 4));
   Assert::check(re.size == 128, "a list OF records is still two words wide");
   Assert::check(list_stride(rl.tb, re) == 128 && list_res(rl.tb, re) == 512,
      "and strides its element row's Σ-layout total, four of them reserving 512 bits");
   Assert::check(list_off(rl.tb, re, 2) == 256, "the one offset law, over the wider element");
}

// Monomorphisation: the identity is the numbers, so the spelling count is
// not a row count, and two different bounds are two different types.
test fn one_instantiation_is_one_row_however_often_it_is_spelled() -> Unit {
   let a = list_insert(empty_table(), 0 - 1, 4);
   let b = list_insert(a.tb, 0 - 1, 4);
   let c = list_insert(b.tb, 0 - 1, 8);
   Assert::check((a.err == 0 && a.tb.n == 1) && (b.err == 0 && b.tb.n == 1),
      "the second spelling of List<Int,4> takes no second row — and is not the duplicate law");
   Assert::check(list_index(b.tb, 0 - 1, 4) == 0, "both spellings answer with the one index");
   Assert::check((c.err == 0 && c.tb.n == 2) && (list_index(c.tb, 0 - 1, 8) == 1),
      "List<Int,8> is another type and takes its own row");
   Assert::check(list_index(c.tb, 0 - 1, 2) == (0 - 1),
      "and an instantiation no row carries has no index");
   Assert::check(list_index(c.tb, 0, 4) == (0 - 1),
      "the element is half the identity: List<P,4> is not List<Int,4>");
}

// The name walk and the number walk read the SAME rows and never each
// other's: a structural row is invisible to one and the only thing the other
// sees.
test fn a_structural_row_answers_no_name() -> Unit {
   let src = Bytes::of_str("Q"::String);
   let l = list_insert(empty_table(), 0 - 1, 4);
   Assert::check(is_named(4) && !is_named(5), "kind 5 is the one kind no name reaches");
   Assert::check(index_of(src, l.tb, Span { start: 0, end: 0 }) == (0 - 1),
      "a list row's nil name is not a name the nil span spells");
   Assert::check(index_of(src, l.tb, Span { start: 0, end: 1 }) == (0 - 1),
      "and it spells no other name either");
   Assert::check(lookup(src, l.tb, Span { start: 0, end: 1 }).kind == 0,
      "so a lookup over a table of list rows alone is the absence");
   let r = insert(src, l.tb, record_row(Span { start: 0, end: 1 }, 128, 3));
   Assert::check(r.err == 0 && r.tb.n == 2,
      "a named row lands past it — a structural row is no phantom duplicate");
   Assert::check((index_of(src, r.tb, Span { start: 0, end: 1 }) == 1) &&
      (list_index(r.tb, 0 - 1, 4) == 0),
      "and each walk answers with its own row's index");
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
