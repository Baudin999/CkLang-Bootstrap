mod Lower

// The Lower pass — the walk. The law lives in Lower.ckh and, for the
// INPUT vertical it serves, in Gen.ckh; this file is its machine. The
// discipline is Eval's, extended one axis: the walk carries a byte position
// in SOURCE and a byte position in TEXT; a NAME resolves in the coherence
// table Recognize registered, and everything else each fn re-derives in
// place — no token buffer, no node table, no fixup list (Law 1). A jump
// whose arm has not run yet is a RESERVED ROW, completed in the same
// expression that produced the arm: the row index rides one local, and no
// list of pending patches exists to be a list of. Count and
// write are ONE walk under `wr`: with `wr` false every emission helper
// advances the text position by its op's declared size; with `wr` true it
// also states the row. The value laws run only under `ck` (the check pass):
// instruction selection depends on syntactic FOLDEDNESS alone, never on an
// interval, so the check, count and write walks of one body take identical
// paths and the declared size IS the emitted size (Law 4; Gen's cells
// assert it).
//
// Modes over one walk:
//    check   ck=true,  wr=false   value laws, per-call-site, recurses callees
//    count   ck=false, wr=false   sizes, slot counts, temp high-water
//    write   ck=false, wr=true    rows; a jump's span is the Σ its arm's own
//                                 rows state, read off the stream
//
// The error table is the shared one (Eval.ckh); the input vertical adds row
// 15: a carve, read length or byte index outside its declared envelope, and
// row 18: a fifth `PATH with mut <expr>;` statement.

// ── outcomes ──────────────────────────────────────────────────────────────

fn gerr(e: Int) -> GOut =
   GOut { err: e, folded: false, value: 0, lo: 0, hi: 0, after: 0, at: 0, tmax: 0, reach: 0, rl: 0 }

fn gfold(v: Int, after: Int, at: Int, tm: Int, reach: Int) -> GOut =
   GOut { err: 0, folded: true, value: v, lo: v, hi: v, after: after, at: at, tmax: tm, reach: reach, rl: 0 }

fn grun(lo: Int, hi: Int, after: Int, at: Int, tm: Int, reach: Int) -> GOut =
   GOut { err: 0, folded: false, value: 0, lo: lo, hi: hi, after: after, at: at, tmax: tm, reach: reach, rl: 0 }

fn gmax(a: Int, b: Int) -> Int = if a > b { a } else { b }

fn gmin(a: Int, b: Int) -> Int = if a < b { a } else { b }

// ── the reached set — the emitted fns, stated by ONE walk ─────────────────
// Which fns a program emits is a SET, and the check walk computes all of it
// in one pass: a runtime call to declaration `i` stands as bit i, unioned
// with everything the callee's own walk reached. Asking the question once
// per candidate — a whole-program check walk per layout row — asked one
// walk to answer eight questions it answers in one, which is eight
// spellings of one fact (Law 2). That is what the old query span bought.
//
// The set is `Table::MAX_FNS` bits wide, the layout's own width, and a call
// to a declaration past that width contributes nothing: the layout has no
// row for it, so it can be no row's answer either.

// 2^i by doubling, so the roster's width has ONE declaration and no power of
// two is spelled twice.
fn rec<8> reach_pow(i: Int, j: Int, p: Int) -> Int =
   if j >= i { p } else { reach_pow(i, j + 1, p * 2) }

fn reach_bit(i: Int) -> Int =
   if (i < 0) || (i >= Table::MAX_FNS) { 0 } else { reach_pow(i, 0, 1) }

// Union. A SUM would double-count the fn two call sites name, so the union
// is the digit walk the language's operators spell.
fn reach_or(a: Int, b: Int) -> Int = reach_or_from(a, b, 1, 0)

fn rec<8> reach_or_from(a: Int, b: Int, p: Int, i: Int) -> Int {
   if i >= Table::MAX_FNS { 0 }
   else if (((a / p) % 2) + ((b / p) % 2)) > 0 { p + reach_or_from(a, b, p * 2, i + 1) }
   else { reach_or_from(a, b, p * 2, i + 1) }
}

fn reach_has(rs: Int, i: Int) -> Bool {
   let b = reach_bit(i);
   if b == 0 { false } else { ((rs / b) % 2) == 1 }
}

fn nil_sp() -> Span = Span { start: 0, end: 0 }

fn gempty() -> GSlots =
   GSlots {
      n: 0,
      s0: nil_sp(), k0: 0, v0: 0, r0: 0 - 1, l0: 0, h0: 0,
      s1: nil_sp(), k1: 0, v1: 0, r1: 0 - 1, l1: 0, h1: 0,
      s2: nil_sp(), k2: 0, v2: 0, r2: 0 - 1, l2: 0, h2: 0,
      s3: nil_sp(), k3: 0, v3: 0, r3: 0 - 1, l3: 0, h3: 0,
      s4: nil_sp(), k4: 0, v4: 0, r4: 0 - 1, l4: 0, h4: 0,
      s5: nil_sp(), k5: 0, v5: 0, r5: 0 - 1, l5: 0, h5: 0,
      s6: nil_sp(), k6: 0, v6: 0, r6: 0 - 1, l6: 0, h6: 0,
      s7: nil_sp(), k7: 0, v7: 0, r7: 0 - 1, l7: 0, h7: 0,
   }

fn gpick(i: Int, w: Int, nv: Int, ov: Int) -> Int = if i == w { nv } else { ov }

fn gpick_sp(i: Int, w: Int, nv: Span, ov: Span) -> Span = if i == w { nv } else { ov }

// The frame with one more binding at slot `f.n` — Eval's bind, with kinds.
fn gbind(f: GSlots, sp: Span, kd: Int, v: Int, rw: Int, lo: Int, hi: Int) -> GSlots =
   GSlots {
      n: f.n + 1,
      s0: gpick_sp(f.n, 0, sp, f.s0), k0: gpick(f.n, 0, kd, f.k0), v0: gpick(f.n, 0, v, f.v0), r0: gpick(f.n, 0, rw, f.r0), l0: gpick(f.n, 0, lo, f.l0), h0: gpick(f.n, 0, hi, f.h0),
      s1: gpick_sp(f.n, 1, sp, f.s1), k1: gpick(f.n, 1, kd, f.k1), v1: gpick(f.n, 1, v, f.v1), r1: gpick(f.n, 1, rw, f.r1), l1: gpick(f.n, 1, lo, f.l1), h1: gpick(f.n, 1, hi, f.h1),
      s2: gpick_sp(f.n, 2, sp, f.s2), k2: gpick(f.n, 2, kd, f.k2), v2: gpick(f.n, 2, v, f.v2), r2: gpick(f.n, 2, rw, f.r2), l2: gpick(f.n, 2, lo, f.l2), h2: gpick(f.n, 2, hi, f.h2),
      s3: gpick_sp(f.n, 3, sp, f.s3), k3: gpick(f.n, 3, kd, f.k3), v3: gpick(f.n, 3, v, f.v3), r3: gpick(f.n, 3, rw, f.r3), l3: gpick(f.n, 3, lo, f.l3), h3: gpick(f.n, 3, hi, f.h3),
      s4: gpick_sp(f.n, 4, sp, f.s4), k4: gpick(f.n, 4, kd, f.k4), v4: gpick(f.n, 4, v, f.v4), r4: gpick(f.n, 4, rw, f.r4), l4: gpick(f.n, 4, lo, f.l4), h4: gpick(f.n, 4, hi, f.h4),
      s5: gpick_sp(f.n, 5, sp, f.s5), k5: gpick(f.n, 5, kd, f.k5), v5: gpick(f.n, 5, v, f.v5), r5: gpick(f.n, 5, rw, f.r5), l5: gpick(f.n, 5, lo, f.l5), h5: gpick(f.n, 5, hi, f.h5),
      s6: gpick_sp(f.n, 6, sp, f.s6), k6: gpick(f.n, 6, kd, f.k6), v6: gpick(f.n, 6, v, f.v6), r6: gpick(f.n, 6, rw, f.r6), l6: gpick(f.n, 6, lo, f.l6), h6: gpick(f.n, 6, hi, f.h6),
      s7: gpick_sp(f.n, 7, sp, f.s7), k7: gpick(f.n, 7, kd, f.k7), v7: gpick(f.n, 7, v, f.v7), r7: gpick(f.n, 7, rw, f.r7), l7: gpick(f.n, 7, lo, f.l7), h7: gpick(f.n, 7, hi, f.h7),
   }

// The frame with slot `i`'s interval replaced — the branch refinement's one
// write, and the store statement's join through that same one spelling
// (Law 2). Every other field is carried unchanged.
fn gnarrow(f: GSlots, i: Int, lo: Int, hi: Int) -> GSlots =
   GSlots {
      n: f.n,
      s0: f.s0, k0: f.k0, v0: f.v0, r0: f.r0, l0: gpick(i, 0, lo, f.l0), h0: gpick(i, 0, hi, f.h0),
      s1: f.s1, k1: f.k1, v1: f.v1, r1: f.r1, l1: gpick(i, 1, lo, f.l1), h1: gpick(i, 1, hi, f.h1),
      s2: f.s2, k2: f.k2, v2: f.v2, r2: f.r2, l2: gpick(i, 2, lo, f.l2), h2: gpick(i, 2, hi, f.h2),
      s3: f.s3, k3: f.k3, v3: f.v3, r3: f.r3, l3: gpick(i, 3, lo, f.l3), h3: gpick(i, 3, hi, f.h3),
      s4: f.s4, k4: f.k4, v4: f.v4, r4: f.r4, l4: gpick(i, 4, lo, f.l4), h4: gpick(i, 4, hi, f.h4),
      s5: f.s5, k5: f.k5, v5: f.v5, r5: f.r5, l5: gpick(i, 5, lo, f.l5), h5: gpick(i, 5, hi, f.h5),
      s6: f.s6, k6: f.k6, v6: f.v6, r6: f.r6, l6: gpick(i, 6, lo, f.l6), h6: gpick(i, 6, hi, f.h6),
      s7: f.s7, k7: f.k7, v7: f.v7, r7: f.r7, l7: gpick(i, 7, lo, f.l7), h7: gpick(i, 7, hi, f.h7),
   }

fn gidx(src: Region, f: GSlots, sp: Span) -> Int {
   if (f.n > 0) && Token::span_eq(src, sp.start, sp.end, f.s0.start, f.s0.end) { 0 }
   else if (f.n > 1) && Token::span_eq(src, sp.start, sp.end, f.s1.start, f.s1.end) { 1 }
   else if (f.n > 2) && Token::span_eq(src, sp.start, sp.end, f.s2.start, f.s2.end) { 2 }
   else if (f.n > 3) && Token::span_eq(src, sp.start, sp.end, f.s3.start, f.s3.end) { 3 }
   else if (f.n > 4) && Token::span_eq(src, sp.start, sp.end, f.s4.start, f.s4.end) { 4 }
   else if (f.n > 5) && Token::span_eq(src, sp.start, sp.end, f.s5.start, f.s5.end) { 5 }
   else if (f.n > 6) && Token::span_eq(src, sp.start, sp.end, f.s6.start, f.s6.end) { 6 }
   else if (f.n > 7) && Token::span_eq(src, sp.start, sp.end, f.s7.start, f.s7.end) { 7 }
   else { 0 - 1 }
}

fn gkind(f: GSlots, i: Int) -> Int {
   if i == 0 { f.k0 } else if i == 1 { f.k1 } else if i == 2 { f.k2 } else if i == 3 { f.k3 }
   else if i == 4 { f.k4 } else if i == 5 { f.k5 } else if i == 6 { f.k6 } else { f.k7 }
}

fn gval(f: GSlots, i: Int) -> Int {
   if i == 0 { f.v0 } else if i == 1 { f.v1 } else if i == 2 { f.v2 } else if i == 3 { f.v3 }
   else if i == 4 { f.v4 } else if i == 5 { f.v5 } else if i == 6 { f.v6 } else { f.v7 }
}

fn glo(f: GSlots, i: Int) -> Int {
   if i == 0 { f.l0 } else if i == 1 { f.l1 } else if i == 2 { f.l2 } else if i == 3 { f.l3 }
   else if i == 4 { f.l4 } else if i == 5 { f.l5 } else if i == 6 { f.l6 } else { f.l7 }
}

fn ghi(f: GSlots, i: Int) -> Int {
   if i == 0 { f.h0 } else if i == 1 { f.h1 } else if i == 2 { f.h2 } else if i == 3 { f.h3 }
   else if i == 4 { f.h4 } else if i == 5 { f.h5 } else if i == 6 { f.h6 } else { f.h7 }
}

fn grow(f: GSlots, i: Int) -> Int {
   if i == 0 { f.r0 } else if i == 1 { f.r1 } else if i == 2 { f.r2 } else if i == 3 { f.r3 }
   else if i == 4 { f.r4 } else if i == 5 { f.r5 } else if i == 6 { f.r6 } else { f.r7 }
}

// One binding's WORDS of the plex: a runtime number is one word, a record
// local is its row's own Σ-size, a list local is its row's RESERVATION — the
// bound's words, never the literal's, because `N` is a maximum and every
// index in `0..N-1` is a word the compiler has already computed (Law 1) —
// and a folded value is none at all (Law 1: a value the compiler computed
// does not exist at run time). A list's own two descriptor words are two such
// folded numbers, so they occupy nothing: only its elements are memory.
fn slot_words(tb: Table, f: GSlots, i: Int) -> Int {
   let k = gkind(f, i);
   if k == 1 { 1 }
   else if k == 4 { gmax(0, rec_words(Table::row_of(tb, grow(f, i)).size)) }
   else if k == 5 { gmax(0, rec_words(Table::list_res(tb, Table::row_of(tb, grow(f, i))))) }
   else { 0 }
}

// Runtime words bound so far — the next runtime binding's first slot index.
fn grt(tb: Table, f: GSlots) -> Int {
   let a = (if f.n > 0 { slot_words(tb, f, 0) } else { 0 }) + (if f.n > 1 { slot_words(tb, f, 1) } else { 0 });
   let b = (if f.n > 2 { slot_words(tb, f, 2) } else { 0 }) + (if f.n > 3 { slot_words(tb, f, 3) } else { 0 });
   let c = (if f.n > 4 { slot_words(tb, f, 4) } else { 0 }) + (if f.n > 5 { slot_words(tb, f, 5) } else { 0 });
   let d = (if f.n > 6 { slot_words(tb, f, 6) } else { 0 }) + (if f.n > 7 { slot_words(tb, f, 7) } else { 0 });
   (a + b) + (c + d)
}

// ── the plex in the frame — record locals, keyed to the coherence table ───
// A `let mut NAME: T = T { … }` local IS memory: it occupies `words(T)` of
// this body's frame, and every field-addressed load and store lands at the
// word the coherence table's own Σ-offset law states (Eval::field_of), never
// at a number computed here. Nothing below reads a field list twice: the
// table's row says where, `field_of` says how wide and how far in.

// The fold word's declared width in bits — the i64 row's own number, the ONE
// declaration of it (Table::ty_size).
fn word_bits() -> Int = Table::ty_size(1)

// A bit offset or a bit width as a whole number of fold words, -1 when it is
// not one. Every leaf of a record is `Int`, so the Σ-layout law lands on word
// boundaries exactly and nothing rounds; a width that does not is no shape
// this emitter lays (Law 4, both directions).
fn rec_words(bits: Int) -> Int =
   if (bits % word_bits()) != 0 { 0 - 1 } else { bits / word_bits() }

// One field path's answer: the frame WORD it names, and the position after
// it.
record GPath { err: Int, word: Int, after: Int }

fn gpath_err(e: Int) -> GPath = GPath { err: e, word: 0, after: 0 }

// `('.' NAME)*` from just after a record local's head name, resolved link by
// link AGAINST THE TABLE: `row` is the row the walk stands on and -1 says it
// stands on an Int leaf. A path that stops on a record is not a leaf and a
// path that descends past one is not a shape — err 1 both ways, the verdict
// the fold reaches on the same source. rec<4>: nesting is acyclic and
// declaration-ordered, so `Table::MAX_RECORDS` links is the whole envelope by
// pigeonhole, exactly as in `Eval::skip_dots`.
fn rec<4> gpath_at(src: Region, len: Int, pos: Int, cx: GCx, row: Int, word: Int, n: Int) -> GPath {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 54 {
      if row >= 0 { gpath_err(1) } else { GPath { err: 0, word: word, after: pos } }
   }
   else if row < 0 { gpath_err(1) }
   else if n >= Table::MAX_RECORDS { gpath_err(1) }
   else {
      let nm = Lexer::next_token(src, len, t.span.end);
      if Lexer::kind_code(nm.kind) != 1 { gpath_err(1) }
      else {
         let f = Eval::field_of(src, len, cx.tb, Table::row_of(cx.tb, row), nm.span);
         let w = rec_words(f.offset);
         if !f.found { gpath_err(1) }
         else if w < 0 { gpath_err(1) }
         else if f.code == 1 { gpath_at(src, len, nm.span.end, cx, 0 - 1, word + w, n + 1) }
         else { gpath_at(src, len, nm.span.end, cx, f.row, word + w, n + 1) }
      }
   }
}

// One PROJECTION path's answer: the frame WORD it names, the position after
// it, and the text position — a field path emits nothing and carries `at`
// unchanged, while an index path walks an EXPRESSION, which is a walk and
// moves one.
record GIdx { err: Int, word: Int, after: Int, at: Int }

fn gidx_err(e: Int) -> GIdx = GIdx { err: e, word: 0, after: 0, at: 0 }

// `'[' expr ']' ('.' NAME)*` from just after a list local's head name. The
// index FOLDS — it is a number the compiler computes from source (Law 1),
// never a computation the machine performs — and it stands inside the
// DECLARED bound, `0..n-1`, outside which it is err 15: the shared table's
// envelope row, the carve's and the byte read's own, because it is the same
// fact and a diagnostic carries one (Law 2). Inside it, `Table::list_off` is
// the address and no number is computed beside that law.
//
// The `('.' NAME)*` tail is `gpath_at` UNCHANGED, entered at the ELEMENT's
// own row: an `Int` element has no field to descend into and a record element
// is not one number, and that walk already states both directions.
fn gindex_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, i: Int) -> GIdx {
   let e = Table::row_of(cx.tb, grow(cx.fr, i));
   let pb = Expect::kind(src, len, pos, 44);
   if pb < 0 { gidx_err(1) }
   else if cx.pd >= Eval::MAX_PD { gidx_err(8) }
   else {
      let ix = gen_expr_at(src, len, pb, gdeeper(cx), at, 0);
      let pc = Expect::kind(src, len, ix.after, 45);
      if ix.err != 0 { gidx_err(ix.err) }
      else if !ix.folded { gidx_err(1) }
      else if pc < 0 { gidx_err(1) }
      else if (ix.value < 0) || (ix.value >= e.n) { gidx_err(15) }
      else {
         let w = rec_words(Table::list_off(cx.tb, e, ix.value));
         let p = gpath_at(src, len, pc, cx, e.erow, gval(cx.fr, i) + w, 0);
         if w < 0 { gidx_err(1) }
         else { GIdx { err: p.err, word: p.word, after: p.after, at: ix.at } }
      }
   }
}

// THE address law of a projection, whichever projection reaches it: a record
// local's field path, a list local's index path. ONE law, read by the load
// and by the store alike, so a store lands exactly at the word a load of the
// same path reads (Law 2) — the point the bootstrap's own
// `list_element_store_leaves_its_neighbours` pins. A binding of any other
// kind names no place at all: a number has no fields and no elements.
fn gtarget_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, i: Int) -> GIdx {
   let k = gkind(cx.fr, i);
   if k == 4 {
      let p = gpath_at(src, len, pos, cx, grow(cx.fr, i), gval(cx.fr, i), 0);
      GIdx { err: p.err, word: p.word, after: p.after, at: at }
   }
   else if k == 5 { gindex_at(src, len, pos, cx, at, i) }
   else { gidx_err(1) }
}

// A projection-addressed LOAD: the path resolved against the table, the word
// it names loaded out of the frame. The interval is the local's own — ONE
// interval over its leaf words, so the proof is sound whichever word the
// path names and STRICT where the words differ. Strict is lawful, lax is
// not (Gen.ckh: soundness is exact, precision is the ratchet).
fn gen_proj_load(src: Region, len: Int, cx: GCx, at: Int, t: Token, i: Int) -> GOut {
   let p = gtarget_at(src, len, t.span.end, cx, at, i);
   if p.err != 0 { gerr(p.err) }
   else {
      let at1 = e_load(cx, p.at, slot_addr(cx, p.word));
      grun(glo(cx.fr, i), ghi(cx.fr, i), p.after, at1, 0, 0)
   }
}

// A literal LAID into a local's words: `at` past the stores, [lo, hi] the
// join of its leaves.
record GLit { err: Int, at: Int, lo: Int, hi: Int }

fn glit_err(e: Int) -> GLit = GLit { err: e, at: 0, lo: 0, hi: 0 }

// The literal at `pb` (just after its `{`) laid into the words from `base`.
// Its SHAPE — coverage both directions, no repeat, every leaf at its declared
// width — is `Eval::fold_lit_at`'s law, judged at the binder before this walk
// runs; this walk PLACES, and places nothing the table did not state.
// The cycle {gen_lit_at, gen_lit_fields, gen_lit_field}: a nested literal
// descends to a record registered strictly EARLIER, so nesting is at most
// `Table::MAX_RECORDS` deep by pigeonhole and each level lays at most
// `Table::MAX_FIELDS` words — 4 × 4 = 16 turns, rec<16>, the fold's own
// number.
fn gen_lit_at(src: Region, len: Int, cx: GCx, at: Int, e: Entry, pb: Int, base: Int) -> GLit {
   let fs = Eval::parse_fields(src, len, e.at);
   let lt = Eval::parse_lit(src, len, pb);
   if fs.err != 0 { glit_err(fs.err) }
   else if lt.err != 0 { glit_err(lt.err) }
   else { gen_lit_fields(src, len, cx, at, fs, lt, base, 0, Table::MAX_INT, Table::MIN_INT) }
}

fn rec<16> gen_lit_fields(src: Region, len: Int, cx: GCx, at: Int, fs: Fields, lt: Lit, base: Int, i: Int, lo: Int, hi: Int) -> GLit {
   if i >= fs.n { GLit { err: 0, at: at, lo: lo, hi: hi } }
   else {
      let j = Eval::lit_index(src, lt, Eval::field_name(fs, i));
      let w = rec_words(Eval::field_off(src, cx.tb, fs, i));
      if j < 0 { glit_err(1) }
      else if w < 0 { glit_err(1) }
      else {
         let r = gen_lit_field(src, len, cx, at, fs, i, Eval::lit_pos(lt, j), base + w);
         if r.err != 0 { r }
         else { gen_lit_fields(src, len, cx, r.at, fs, lt, base, i + 1, gmin(lo, r.lo), gmax(hi, r.hi)) }
      }
   }
}

// ONE field word of the initializer. The store lands even where the leaf
// FOLDS: a mutable local is memory, and a later store lands IN it — the same
// law a runtime let's slot keeps, one axis further (Gen.ckh, the plex).
fn gen_lit_field(src: Region, len: Int, cx: GCx, at: Int, fs: Fields, i: Int, q: Int, w: Int) -> GLit {
   if Eval::field_is_int(src, fs, i) {
      let v = Eval::eval_leaf_at(src, len, q);
      if v.err != 0 { glit_err(v.err) }
      else {
         let a1 = e_imm(cx, at, v.value);
         GLit { err: 0, at: e_store(cx, a1, slot_addr(cx, w)), lo: v.value, hi: v.value }
      }
   }
   else {
      let k = Eval::field_rec(src, cx.tb, fs, i);
      let hd = Lexer::next_token(src, len, q);
      if k < 0 { glit_err(1) }
      else {
         let pb = Expect::kind(src, len, hd.span.end, 40);
         if pb < 0 { glit_err(1) }
         else { gen_lit_at(src, len, cx, at, Table::row_of(cx.tb, k), pb, w) }
      }
   }
}

// ── the list in the frame — the reservation is laid whole ─────────────────
// A `let mut NAME: List<T,N> = [ … ]` local IS memory, and the memory is the
// RESERVATION the bound names, never the literal's length: `N` is a maximum
// (docs/values.md), so every index in `0..N-1` is a word this walk has
// already computed. The elements the literal writes are laid at
// `Table::list_off`'s own offsets and every word past them is laid ZERO —
// that zero is not a convenience but the value that IS there, which is why
// the fold reads the same number out of the same element.
//
// rec<16>: `Table::MAX_LIST_N` elements, one per turn. The record cycle it
// enters stands strictly BELOW it and never calls back — a field's declared
// type is `Int` or a record, never a list — exactly as `Eval::fold_elems`
// measures the same walk.
fn rec<16> gen_elems(src: Region, len: Int, cx: GCx, at: Int, e: Entry, pb: Int, base: Int, k: Int, i: Int, lo: Int, hi: Int) -> GLit {
   if i >= k { gen_zeros(cx, at, e, base, k, lo, hi) }
   else {
      let w = rec_words(Table::list_off(cx.tb, e, i));
      let q = Eval::elem_pos_at(src, len, pb, i);
      if (w < 0) || (q < 0) { glit_err(1) }
      else {
         let r = gen_elem(src, len, cx, at, e, q, base + w);
         if r.err != 0 { r }
         else { gen_elems(src, len, cx, r.at, e, pb, base, k, i + 1, gmin(lo, r.lo), gmax(hi, r.hi)) }
      }
   }
}

// ONE element at its declared type — `gen_lit_field`'s law, one axis over:
// an `Int` element is its decimal as one immediate stored at the word, and a
// record element is that record's own literal laid from the same word by the
// walk that already lays one. The store lands even where the leaf FOLDS, for
// the mutable local's own reason (Gen.ckh, the plex).
fn gen_elem(src: Region, len: Int, cx: GCx, at: Int, e: Entry, q: Int, w: Int) -> GLit {
   if e.erow < 0 {
      let v = Eval::eval_leaf_at(src, len, q);
      if v.err != 0 { glit_err(v.err) }
      else {
         let a1 = e_imm(cx, at, v.value);
         GLit { err: 0, at: e_store(cx, a1, slot_addr(cx, w)), lo: v.value, hi: v.value }
      }
   }
   else {
      let pb = Expect::kind(src, len, Lexer::next_token(src, len, q).span.end, 40);
      if pb < 0 { glit_err(1) }
      else { gen_lit_at(src, len, cx, at, Table::row_of(cx.tb, e.erow), pb, w) }
   }
}

// The reservation past the written elements: every word from element `k` to
// the bound, laid ZERO. A literal that writes the whole bound leaves none,
// and the interval joins the 0 exactly when a word carries one — over-cover
// is as wrong as under (Law 4).
fn gen_zeros(cx: GCx, at: Int, e: Entry, base: Int, k: Int, lo: Int, hi: Int) -> GLit {
   let w0 = rec_words(Table::list_off(cx.tb, e, k));
   let wn = rec_words(Table::list_res(cx.tb, e));
   if (w0 < 0) || (wn < 0) { glit_err(1) }
   else if w0 >= wn { GLit { err: 0, at: at, lo: lo, hi: hi } }
   else {
      GLit { err: 0, at: gen_zero_words(cx, at, base + w0, wn - w0, 0),
         lo: gmin(lo, 0), hi: gmax(hi, 0) }
   }
}

// rec<256>: `Table::MAX_LIST_N` elements of at most `Table::MAX_RECORDS` ×
// `Table::MAX_FIELDS` words each — the widest reservation the two rosters
// admit, and this walk's whole envelope by pigeonhole.
fn rec<256> gen_zero_words(cx: GCx, at: Int, w0: Int, n: Int, i: Int) -> Int {
   if i >= n { at }
   else {
      let a1 = e_imm(cx, at, 0);
      let a2 = e_store(cx, a1, slot_addr(cx, w0 + i));
      gen_zero_words(cx, a2, w0, n, i + 1)
   }
}

fn lay_zero() -> Lay =
   Lay {
      tmain: 0, wmain: 0, nsm: 0,
      e0: false, w0: 0, n0: 0, t0: 0,
      e1: false, w1: 0, n1: 0, t1: 0,
      e2: false, w2: 0, n2: 0, t2: 0,
      e3: false, w3: 0, n3: 0, t3: 0,
      e4: false, w4: 0, n4: 0, t4: 0,
      e5: false, w5: 0, n5: 0, t5: 0,
      e6: false, w6: 0, n6: 0, t6: 0,
      e7: false, w7: 0, n7: 0, t7: 0,
   }

fn gdeeper(cx: GCx) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: cx.ck, wr: cx.wr, out: cx.out, ir: cx.ir, fb: cx.fb, ns: cx.ns, fr: cx.fr, call: cx.call, pd: cx.pd + 1, ly: cx.ly }

fn gwith(cx: GCx, fr: GSlots) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: cx.ck, wr: cx.wr, out: cx.out, ir: cx.ir, fb: cx.fb, ns: cx.ns, fr: fr, call: cx.call, pd: cx.pd, ly: cx.ly }

// The callee's context: a fresh expression at one more call level. Under
// `wr` the callee frame's own base and slot count replace the caller's.
fn gcallee(cx: GCx, fr: GSlots, fb: Int, ns: Int) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: cx.ck, wr: cx.wr, out: cx.out, ir: cx.ir, fb: fb, ns: ns, fr: fr, call: cx.call + 1, pd: 0, ly: cx.ly }

// The same walk, silenced to a count. It survives at exactly ONE caller —
// `ref_probe`, where a DECISION (does this condition refine a slot's
// interval?) has to be reached before the arms are walked at all, so there
// are no rows for it to read. Every other former caller sized a jump, and a
// jump's size is a number the stream states: those are gone (plan.md §6).
// One nesting of walk-in-walk, never two — a count walk launches no walk of
// its own.
fn gcount(cx: GCx) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: false, wr: false, out: cx.out, ir: cx.ir, fb: cx.fb, ns: cx.ns, fr: cx.fr, call: cx.call, pd: cx.pd, ly: cx.ly }

// ── emission helpers — one per op, count and write in one place ───────────
// Text positions are text-relative throughout: the image's text field starts
// at Elf::TEXT_OFF2 and the ONE flush at the end of the pipeline adds it, so
// no helper here knows where the headers end. Slot addresses are absolute:
// the plex loads at Elf::DATA_VADDR.

fn slot_addr(cx: GCx, i: Int) -> Int = (Elf::DATA_VADDR + cx.fb) + (Emit::I64_SIZE * i)

fn temp_addr(cx: GCx, t: Int) -> Int = (Elf::DATA_VADDR + cx.fb) + (Emit::I64_SIZE * (cx.ns + t))

// The ONE write-mode door. Both modes move `at` by the SAME number — the
// size the row's own op declares, read through `Ir::size_of`, which reads
// the encoder's own `*_SIZE` const (Law 2: one declaration per length).
// What write mode adds is not a different arithmetic but a ROW: the
// instruction stated once, kept, and laid by the single decision-free walk
// at the end of the pipeline (plan.md §6). A counting walk pushes nothing,
// so a sizing re-walk nested inside a write walk cannot contribute a byte.

fn e_push(cx: GCx, ins: Instr) -> Int = if cx.wr { Ir::push(cx.ir, ins) } else { 0 }

fn e_row(cx: GCx, at: Int, ins: Instr) -> Int {
   e_push(cx, ins);
   at + Ir::size_of(ins.op)
}

fn e_load(cx: GCx, at: Int, addr: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_LOAD_RAX, a: addr, b: 0, c: 0 })

fn e_load2(cx: GCx, at: Int, addr: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_LOAD_RCX, a: addr, b: 0, c: 0 })

fn e_loadb(cx: GCx, at: Int, addr: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_LOADB_RAX, a: addr, b: 0, c: 0 })

fn e_store(cx: GCx, at: Int, addr: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_STORE_RAX, a: addr, b: 0, c: 0 })

fn e_imm(cx: GCx, at: Int, v: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_IMM_RAX, a: v, b: 0, c: 0 })

fn e_imm2(cx: GCx, at: Int, v: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_IMM_RCX, a: v, b: 0, c: 0 })

fn e_rcx(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_RCX_FROM_RAX, a: 0, b: 0, c: 0 })

fn e_add(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_ADD_RCX, a: 0, b: 0, c: 0 })

fn e_sub(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_SUB_RCX, a: 0, b: 0, c: 0 })

fn e_mul(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_MUL_RCX, a: 0, b: 0, c: 0 })

fn e_divq(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_DIV_QUOT, a: 0, b: 0, c: 0 })

fn e_divr(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_DIV_REM, a: 0, b: 0, c: 0 })

fn e_cmp(cx: GCx, at: Int, code: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_CMP_SET, a: code, b: 0, c: 0 })

fn e_not(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_NOT01, a: 0, b: 0, c: 0 })

fn e_test(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_TEST_RAX, a: 0, b: 0, c: 0 })

fn e_jz(cx: GCx, at: Int, rel: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_JZ, a: rel, b: 0, c: 0 })

fn e_jnz(cx: GCx, at: Int, rel: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_JNZ, a: rel, b: 0, c: 0 })

fn e_jmp(cx: GCx, at: Int, rel: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_JMP, a: rel, b: 0, c: 0 })

fn e_call(cx: GCx, at: Int, rel: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_CALL, a: rel, b: 0, c: 0 })

// The input path's one syscall sequence: fd 0 is the read's own OPERAND,
// not a second op (Law 2) — the row carries exactly what `Emit::emit_read`
// is handed, in the encoder's own parameter order.
fn e_read(cx: GCx, at: Int, buf: Int, len: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_READ, a: 0, b: buf, c: len })

fn e_exit(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_EXIT_RAX, a: 0, b: 0, c: 0 })

fn e_ret(cx: GCx, at: Int) -> Int =
   e_row(cx, at, Instr { op: Ir::OP_RET, a: 0, b: 0, c: 0 })

// ── the reserved row — the displacement the stream states ─────────────────
// A jump's displacement is Σ `size_of` over the rows of the arm it jumps
// across. That Σ is exactly the distance the walk's own `at` moved while
// those rows were pushed, so the jump row is RESERVED before the arm runs
// and COMPLETED after it: the stream is the construction medium (plan.md
// §6). Nothing re-walks source to re-derive a length the rows already
// state — a second walk would be a SECOND SPELLING of that length (Law 2),
// and two spellings of one number is the thing this compiler does not do.
//
// `e_mark` is the index the next push will occupy — the stream's own fill
// level, never a count the walk keeps beside it. `e_fix` writes the
// completed row back at that index through `Ir::put`, which moves no header
// word: the op is the op the row was reserved with, so neither the stream's
// text nor its STEPs move — only the operand that was outstanding lands.
// In count mode nothing was pushed, so nothing is marked and nothing is
// completed, and `at` moves by the same declared size either way.

fn e_mark(cx: GCx) -> Int = if cx.wr { Ir::totals(cx.ir).n } else { 0 }

fn e_fix(cx: GCx, row: Int, op: Int, rel: Int) -> Int =
   if cx.wr { Ir::put(cx.ir, row, Instr { op: op, a: rel, b: 0, c: 0 }) } else { 0 }

// ── interval arithmetic — the checked word's bounds, refused not clamped ──
// Each op combines the operand intervals through the same CERT pre-checks
// Eval folds with: a bound that leaves the word is err 5, exactly as a
// folded value that leaves it. The result is an over-approximation of the
// runtime set — sound always, strict sometimes — and it gates REFUSALS
// only, never an instruction (the header's law).

record Iv { err: Int, lo: Int, hi: Int }

fn iv_ok(lo: Int, hi: Int) -> Iv = Iv { err: 0, lo: lo, hi: hi }

fn iv_err(e: Int) -> Iv = Iv { err: e, lo: 0, hi: 0 }

fn iv_add(alo: Int, ahi: Int, blo: Int, bhi: Int) -> Iv {
   if Eval::add_ovf(alo, blo) || Eval::add_ovf(ahi, bhi) { iv_err(5) }
   else { iv_ok(alo + blo, ahi + bhi) }
}

fn iv_sub(alo: Int, ahi: Int, blo: Int, bhi: Int) -> Iv {
   if Eval::sub_ovf(alo, bhi) || Eval::sub_ovf(ahi, blo) { iv_err(5) }
   else { iv_ok(alo - bhi, ahi - blo) }
}

// The four corner products; each pre-checked, then min/max.
fn iv_mul(alo: Int, ahi: Int, blo: Int, bhi: Int) -> Iv {
   let bad = (Eval::mul_ovf(alo, blo) || Eval::mul_ovf(alo, bhi)) || (Eval::mul_ovf(ahi, blo) || Eval::mul_ovf(ahi, bhi));
   if bad { iv_err(5) }
   else {
      let p0 = alo * blo;
      let p1 = alo * bhi;
      let p2 = ahi * blo;
      let p3 = ahi * bhi;
      iv_ok(gmin(gmin(p0, p1), gmin(p2, p3)), gmax(gmax(p0, p1), gmax(p2, p3)))
   }
}

// A runtime divisor must EXCLUDE zero — the compiler cannot fold the
// exclusion and a runtime check does not exist (Law 1), so an interval
// spanning zero is err 4. MIN over -1 is the word's one overflow (err 5).
// The divisor's sign is constant across its interval, so truncating
// division is monotone in each argument and the corners bound the result.
fn iv_div(alo: Int, ahi: Int, blo: Int, bhi: Int) -> Iv {
   if (blo <= 0) && (bhi >= 0) { iv_err(4) }
   else if (alo == Table::MIN_INT) && ((blo <= (0 - 1)) && (bhi >= (0 - 1))) { iv_err(5) }
   else {
      let q0 = alo / blo;
      let q1 = alo / bhi;
      let q2 = ahi / blo;
      let q3 = ahi / bhi;
      iv_ok(gmin(gmin(q0, q1), gmin(q2, q3)), gmax(gmax(q0, q1), gmax(q2, q3)))
   }
}

// |remainder| < max|divisor|, signed with the dividend — the machine op's
// own law. A divisor bound of MIN would overflow its absolute value, so
// the magnitude is capped at MAX exactly there (a wider bound, still
// sound).
fn iv_rem(alo: Int, ahi: Int, blo: Int, bhi: Int) -> Iv {
   if (blo <= 0) && (bhi >= 0) { iv_err(4) }
   else if (alo == Table::MIN_INT) && ((blo <= (0 - 1)) && (bhi >= (0 - 1))) { iv_err(5) }
   else {
      let ba = if blo == Table::MIN_INT { Table::MAX_INT } else if blo < 0 { (0 - blo) - 1 } else { blo - 1 };
      let bb = if bhi == Table::MIN_INT { Table::MAX_INT } else if bhi < 0 { (0 - bhi) - 1 } else { bhi - 1 };
      let m = gmax(ba, bb);
      iv_ok(if alo < 0 { 0 - m } else { 0 }, if ahi > 0 { m } else { 0 })
   }
}

fn iv_of(op: Int, alo: Int, ahi: Int, blo: Int, bhi: Int) -> Iv {
   if op == 43 { iv_add(alo, ahi, blo, bhi) }
   else if op == 45 { iv_sub(alo, ahi, blo, bhi) }
   else if op == 42 { iv_mul(alo, ahi, blo, bhi) }
   else if op == 47 { iv_div(alo, ahi, blo, bhi) }
   else { iv_rem(alo, ahi, blo, bhi) }
}

// ── the input constructs, recognized by their spelling ────────────────────

// Whether the token at `pos` opens `IDENT '::' IDENT` whose head spells
// `head` and member spells `mem`; the position after the member, or -1.
fn qual_at(src: Region, len: Int, pos: Int, head: String, mem: String) -> Int {
   if pos < 0 { 0 - 1 }
   else {
      let t = Lexer::next_token(src, len, pos);
      if Lexer::kind_code(t.kind) != 1 { 0 - 1 }
      else if !Token::word_is(src, t, head) { 0 - 1 }
      else {
         let pc = Expect::kind(src, len, t.span.end, 50);
         Expect::word(src, len, pc, mem)
      }
   }
}

fn pin_err(e: Int) -> Pin = Pin { err: e, name: nil_sp(), value: 0, after: 0 }

fn usize_pin(src: Region, len: Int, tb: Table, pos: Int) -> Pin {
   let pl = Expect::kind(src, len, pos, 42);
   if pl < 0 { pin_err(1) }
   else {
      let t = Lexer::next_token(src, len, pl);
      if Lexer::kind_code(t.kind) != 1 { pin_err(1) }
      else {
         let pr = Expect::kind(src, len, t.span.end, 43);
         let pc = Expect::kind(src, len, pr, 50);
         let pu = Expect::word(src, len, pc, "usize"::String);
         if pu < 0 { pin_err(1) }
         else {
            let cr = Table::lookup(src, tb, t.span);
            if cr.kind != 2 { pin_err(1) }
            else if !Table::is_number(cr.code) { pin_err(1) }
            else {
               let v = Eval::eval_const_init(src, len, cr.at, tb, cr.code);
               if v.err != 0 { pin_err(v.err) }
               else { Pin { err: 0, name: t.span, value: v.value, after: pu } }
            }
         }
      }
   }
}

fn carve_err(e: Int) -> Carve = Carve { err: e, base: nil_sp(), reg: nil_sp(), kname: nil_sp(), k: 0, after: 0 }

// No carve at all — what a HELPER body's closing step carries, because a
// release statement stands in main's body and nowhere else.
fn no_carve() -> Carve = carve_err(0)

// `Floor::munmap(B, (K)::usize);` at statement position — the release. It
// folds to nothing: the reservation is released as one thing when the
// process exits, and the spelling states exactly that. Names must match
// the carve's (Law 2: one carve, one pair of names). Returns the position
// after the ';', -1 when the statement is absent, the negated error when
// it is malformed.
fn munmap_at(src: Region, len: Int, tb: Table, pos: Int, base: Span, kname: Span) -> Int {
   let pm = qual_at(src, len, pos, "Floor"::String, "munmap"::String);
   if pm < 0 { 0 - 1 }
   else {
      let pl = Expect::kind(src, len, pm, 42);
      let bt = Lexer::next_token(src, len, pl);
      let pcm = Expect::kind(src, len, bt.span.end, 53);
      if pcm < 0 { 0 - 2 }
      else {
         let kp = usize_pin(src, len, tb, pcm);
         if kp.err != 0 { 0 - 2 }
         else {
            let pr = Expect::kind(src, len, kp.after, 43);
            let ps = Expect::kind(src, len, pr, 52);
            if ps < 0 { 0 - 2 }
            else if !Token::span_eq(src, bt.span.start, bt.span.end, base.start, base.end) { 0 - 2 }
            else if !Token::span_eq(src, kp.name.start, kp.name.end, kname.start, kname.end) { 0 - 2 }
            else { ps }
         }
      }
   }
}

// The fn index a name span carries, or -1 — the inverse of nth_fn.
fn fn_index(src: Region, len: Int, sec: Int, sp: Span) -> Int = fn_index_from(src, len, sec, sp, 0, 0)

fn rec<20> fn_index_from(src: Region, len: Int, pos: Int, sp: Span, i: Int, seen: Int) -> Int {
   if seen > 20 { 0 - 1 }
   else {
      let d = Recognize::next_decl(src, len, pos);
      if d.kind == 0 { 0 - 1 }
      else if (d.kind == 2) && Token::span_eq(src, sp.start, sp.end, d.name.span.start, d.name.span.end) { i }
      else if d.kind == 2 { fn_index_from(src, len, d.after, sp, i + 1, seen + 1) }
      else { fn_index_from(src, len, d.after, sp, i, seen + 1) }
   }
}

// ── the layout — computed once, carried as a value, derived from scans ────
// Per fn (main included at its index): whether it is EMITTED (reached by a
// runtime call from main — the reach the check walk computes), its frame
// words, its slot count, its body's text size. Main's own row is all
// zeros: its frame sits first at plex offset k and its text at offset 0,
// both spelled by the formulas below, never twice.

fn lay_em(ly: Lay, i: Int) -> Bool {
   if i == 0 { ly.e0 } else if i == 1 { ly.e1 } else if i == 2 { ly.e2 } else if i == 3 { ly.e3 }
   else if i == 4 { ly.e4 } else if i == 5 { ly.e5 } else if i == 6 { ly.e6 } else { ly.e7 }
}

fn lay_w(ly: Lay, i: Int) -> Int {
   if i == 0 { ly.w0 } else if i == 1 { ly.w1 } else if i == 2 { ly.w2 } else if i == 3 { ly.w3 }
   else if i == 4 { ly.w4 } else if i == 5 { ly.w5 } else if i == 6 { ly.w6 } else { ly.w7 }
}

fn lay_ns(ly: Lay, i: Int) -> Int {
   if i == 0 { ly.n0 } else if i == 1 { ly.n1 } else if i == 2 { ly.n2 } else if i == 3 { ly.n3 }
   else if i == 4 { ly.n4 } else if i == 5 { ly.n5 } else if i == 6 { ly.n6 } else { ly.n7 }
}

fn lay_ts(ly: Lay, i: Int) -> Int {
   if i == 0 { ly.t0 } else if i == 1 { ly.t1 } else if i == 2 { ly.t2 } else if i == 3 { ly.t3 }
   else if i == 4 { ly.t4 } else if i == 5 { ly.t5 } else if i == 6 { ly.t6 } else { ly.t7 }
}

// The frame base of fn `i`: the carve, then main's frame, then every
// emitted frame declared before it — the Σ-offset law, prefix sums over
// declaration order (docs/sizes.md). rec<8>: the fn envelope,
// Table::MAX_FNS — a literal only because `rec<N>` reads an integer token.
fn fb_of(ly: Lay, k: Int, i: Int) -> Int =
   (k + (Emit::I64_SIZE * ly.wmain)) + (Emit::I64_SIZE * fb_sum(ly, i, 0))

fn rec<8> fb_sum(ly: Lay, i: Int, j: Int) -> Int {
   if j >= i { 0 }
   else if lay_em(ly, j) { lay_w(ly, j) + fb_sum(ly, i, j + 1) }
   else { fb_sum(ly, i, j + 1) }
}

// The text offset of fn `i`: main's code and epilogue, then every emitted
// body (ret included) declared before it — the same law, in bytes of text.
fn toff_of(ly: Lay, i: Int) -> Int = (ly.tmain + Emit::EXIT_RAX_SIZE) + toff_sum(ly, i, 0)

fn rec<8> toff_sum(ly: Lay, i: Int, j: Int) -> Int {
   if j >= i { 0 }
   else if lay_em(ly, j) { (lay_ts(ly, j) + Emit::RET_SIZE) + toff_sum(ly, i, j + 1) }
   else { toff_sum(ly, i, j + 1) }
}

fn plex_of(ly: Lay, k: Int) -> Int =
   (k + (Emit::I64_SIZE * ly.wmain)) + (Emit::I64_SIZE * fb_sum(ly, Table::MAX_FNS, 0))

// There is no `text_of(ly)`. The image's text size is a number the STREAM
// states — Σ `size_of` over exactly the rows the write walk stood — and the
// pipeline reads it there (`Ir::totals(ir).text`). A layout-side Σ of the
// same length would be a second spelling of it (Law 2).

// ── the arguments of one call — values, intervals, temp seats ─────────────
// A runtime argument is evaluated and PARKED in a caller temp before the
// next argument runs, because an argument may itself contain a call to the
// SAME callee — writing param slots as we go would let the inner call
// overwrite the outer's arguments. Temps are dense: the i-th RUNTIME
// argument parks at temp d + i(runtime-only count), folded arguments park
// nowhere (a computed value occupies no memory — Law 1).

record GArg { err: Int, done: Bool, has: Bool, folded: Bool, value: Int, lo: Int, hi: Int, tidx: Int, after: Int, at: Int, tmax: Int, reach: Int }

record GArgs {
   err: Int, n: Int,
   f0: Bool, x0: Int, lo0: Int, hi0: Int, t0: Int,
   f1: Bool, x1: Int, lo1: Int, hi1: Int, t1: Int,
   f2: Bool, x2: Int, lo2: Int, hi2: Int, t2: Int,
   f3: Bool, x3: Int, lo3: Int, hi3: Int, t3: Int,
   after: Int, at: Int, tmax: Int, reach: Int, rt: Int,
}

fn no_gargs(at: Int) -> GArgs =
   GArgs {
      err: 0, n: 0,
      f0: false, x0: 0, lo0: 0, hi0: 0, t0: 0,
      f1: false, x1: 0, lo1: 0, hi1: 0, t1: 0,
      f2: false, x2: 0, lo2: 0, hi2: 0, t2: 0,
      f3: false, x3: 0, lo3: 0, hi3: 0, t3: 0,
      after: 0, at: at, tmax: 0, reach: 0, rt: 0,
   }

fn garg_folded(ac: GArgs, i: Int) -> Bool {
   if i == 0 { ac.f0 } else if i == 1 { ac.f1 } else if i == 2 { ac.f2 } else { ac.f3 }
}

fn garg_value(ac: GArgs, i: Int) -> Int {
   if i == 0 { ac.x0 } else if i == 1 { ac.x1 } else if i == 2 { ac.x2 } else { ac.x3 }
}

fn garg_lo(ac: GArgs, i: Int) -> Int {
   if i == 0 { ac.lo0 } else if i == 1 { ac.lo1 } else if i == 2 { ac.lo2 } else { ac.lo3 }
}

fn garg_hi(ac: GArgs, i: Int) -> Int {
   if i == 0 { ac.hi0 } else if i == 1 { ac.hi1 } else if i == 2 { ac.hi2 } else { ac.hi3 }
}

fn garg_tidx(ac: GArgs, i: Int) -> Int {
   if i == 0 { ac.t0 } else if i == 1 { ac.t1 } else if i == 2 { ac.t2 } else { ac.t3 }
}

fn push_garg(ac: GArgs, s: GArg) -> GArgs {
   if s.err != 0 {
      GArgs { err: s.err, n: 0, f0: false, x0: 0, lo0: 0, hi0: 0, t0: 0, f1: false, x1: 0, lo1: 0, hi1: 0, t1: 0, f2: false, x2: 0, lo2: 0, hi2: 0, t2: 0, f3: false, x3: 0, lo3: 0, hi3: 0, t3: 0, after: 0, at: 0, tmax: 0, reach: 0, rt: 0 }
   }
   else {
      GArgs {
         err: 0,
         n: if s.has { ac.n + 1 } else { ac.n },
         f0: if (ac.n == 0) && s.has { s.folded } else { ac.f0 },
         x0: gpick(ac.n, 0, s.value, ac.x0), lo0: gpick(ac.n, 0, s.lo, ac.lo0), hi0: gpick(ac.n, 0, s.hi, ac.hi0), t0: gpick(ac.n, 0, s.tidx, ac.t0),
         f1: if (ac.n == 1) && s.has { s.folded } else { ac.f1 },
         x1: gpick(ac.n, 1, s.value, ac.x1), lo1: gpick(ac.n, 1, s.lo, ac.lo1), hi1: gpick(ac.n, 1, s.hi, ac.hi1), t1: gpick(ac.n, 1, s.tidx, ac.t1),
         f2: if (ac.n == 2) && s.has { s.folded } else { ac.f2 },
         x2: gpick(ac.n, 2, s.value, ac.x2), lo2: gpick(ac.n, 2, s.lo, ac.lo2), hi2: gpick(ac.n, 2, s.hi, ac.hi2), t2: gpick(ac.n, 2, s.tidx, ac.t2),
         f3: if (ac.n == 3) && s.has { s.folded } else { ac.f3 },
         x3: gpick(ac.n, 3, s.value, ac.x3), lo3: gpick(ac.n, 3, s.lo, ac.lo3), hi3: gpick(ac.n, 3, s.hi, ac.hi3), t3: gpick(ac.n, 3, s.tidx, ac.t3),
         after: s.after, at: s.at, tmax: gmax(ac.tmax, s.tmax), reach: reach_or(ac.reach, s.reach), rt: if s.has && !s.folded { ac.rt + 1 } else { ac.rt },
      }
   }
}

// ── the walk — one grammar, three modes ───────────────────────────────────
// The cycle {gen_expr_at, gen_mul_at, gen_atom_at, gen_if_at, gen_else_at,
// gen_cond_at, gen_cand_at, gen_cprim_at, gen_tatom_at, gen_call_at,
// gen_arg_at, gen_args_at, gen_read_at, gen_lets_at, gen_main_walk,
// measure_fn}. Its turn bound is Eval's own product — 9 nesting levels ×
// 9 chain links × 9 call levels = 729 turns on one path — DOUBLED once:
// under `ck` a condition launches ONE count sub-walk in `ref_probe` (which
// launches none), and compile's measure helper stands under the pipeline,
// not under a walk. 729 outer + 729 nested = 1458 turns ⇒ rec<1457>, on
// this member alone (E0901/E0902).

fn rec<1457> gen_expr_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let l = gen_mul_at(src, len, pos, cx, at, d);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      let op = Eval::op_char(src, t);
      if !Eval::is_add_op(op) { l }
      else { gen_bin_tail(src, len, t.span.end, cx, d, l, op, 1) }
   }
}

fn gen_mul_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let l = gen_atom_at(src, len, pos, cx, at, d);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      let op = Eval::op_char(src, t);
      if !Eval::is_mul_op(op) { l }
      else { gen_bin_tail(src, len, t.span.end, cx, d, l, op, 2) }
   }
}

// The one binary combiner. `tier` names the right operand's production —
// 1: mul (an expr's tail), 2: atom (a mul's tail), 3: expr (a comparison's
// operand). The operand discipline (the header's law): a folded left costs
// nothing and swaps in over rcx after the right runs; a runtime left parks
// in temp d while the right runs one temp deeper.
fn gen_rhs(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int, tier: Int) -> GOut {
   if tier == 1 { gen_mul_at(src, len, pos, cx, at, d) }
   else if tier == 2 { gen_atom_at(src, len, pos, cx, at, d) }
   else { gen_expr_at(src, len, pos, cx, at, d) }
}

fn gen_bin_tail(src: Region, len: Int, rp: Int, cx: GCx, d: Int, l: GOut, op: Int, tier: Int) -> GOut {
   if l.folded {
      let r = gen_rhs(src, len, rp, cx, l.at, d, tier);
      if r.err != 0 { r }
      else if r.folded {
         let f = g_apply(op, l.value, r.value, r.after);
         if f.err != 0 { gerr(f.err) }
         else { gfold(f.value, r.after, r.at, gmax(l.tmax, r.tmax), reach_or(l.reach, r.reach)) }
      }
      else {
         let at1 = e_rcx(cx, r.at);
         let at2 = e_imm(cx, at1, l.value);
         let at3 = e_op(cx, at2, op);
         let iv = if cx.ck { iv_of(op, l.value, l.value, r.lo, r.hi) } else { iv_ok(0, 0) };
         if iv.err != 0 { gerr(iv.err) }
         else { grun(iv.lo, iv.hi, r.after, at3, gmax(l.tmax, r.tmax), reach_or(l.reach, r.reach)) }
      }
   }
   else {
      let at1 = e_store(cx, l.at, temp_addr(cx, d));
      let r = gen_rhs(src, len, rp, cx, at1, d + 1, tier);
      if r.err != 0 { r }
      else {
         let at2 = if r.folded { e_imm2(cx, r.at, r.value) } else { e_rcx(cx, r.at) };
         let at3 = e_load(cx, at2, temp_addr(cx, d));
         let at4 = e_op(cx, at3, op);
         let iv = if cx.ck { iv_of(op, l.lo, l.hi, r.lo, r.hi) } else { iv_ok(0, 0) };
         if iv.err != 0 { gerr(iv.err) }
         else { grun(iv.lo, iv.hi, r.after, at4, gmax(gmax(l.tmax, r.tmax), d + 1), reach_or(l.reach, r.reach)) }
      }
   }
}

fn e_op(cx: GCx, at: Int, op: Int) -> Int {
   if op == 43 { e_add(cx, at) }
   else if op == 45 { e_sub(cx, at) }
   else if op == 42 { e_mul(cx, at) }
   else if op == 47 { e_divq(cx, at) }
   else { e_divr(cx, at) }
}

// The checked fold of one operator — Eval's own tables, dispatched.
fn g_apply(op: Int, a: Int, b: Int, after: Int) -> EvalOut {
   if Eval::is_add_op(op) { Eval::apply_add(op, a, b, after) }
   else { Eval::apply_mul(op, a, b, after) }
}

// ── atoms ─────────────────────────────────────────────────────────────────

fn gen_atom_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let t = Lexer::next_token(src, len, pos);
   let k = Lexer::kind_code(t.kind);
   if k == 2 {
      let f = Eval::eval_int_lit(src, t);
      if f.err != 0 { gerr(f.err) } else { gfold(f.value, f.after, at, 0, 0) }
   }
   else if k == 1 {
      let t2 = Lexer::next_token(src, len, t.span.end);
      let k2 = Lexer::kind_code(t2.kind);
      if k2 == 50 { gen_qual_at(src, len, pos, cx, at, d, t) }
      else if k2 == 42 {
         if cx.pd >= Eval::MAX_PD { gerr(8) }
         else {
            let fr = Eval::fn_ref(src, len, cx.tb, t.span);
            if fr.bad || !fr.found { gerr(1) }
            else { gen_call_at(src, len, t2.span.end, gdeeper(cx), at, d, fr, t.span) }
         }
      }
      else { gen_name_at(src, len, cx, at, t) }
   }
   else if k == 42 { gen_group_at(src, len, t.span.end, cx, at, d) }
   else if k == 136 {
      if cx.pd >= Eval::MAX_PD { gerr(8) }
      else { gen_if_at(src, len, t.span.end, gdeeper(cx), at, d) }
   }
   else { gerr(1) }
}

// A bare name: the frame first, then an Int const — Eval's mode-1 law. An
// address or a region is not a value (docs/sizes.md §"The region's address
// is not a value"): kinds 2 and 3 refuse in every NUMBER position. A record
// and a list are not one number either, and the very same refusal states it:
// a projection is what reads them, and a name standing with no projection
// reaches `gtarget_at` with nothing for either walk to resolve.
fn gen_name_at(src: Region, len: Int, cx: GCx, at: Int, t: Token) -> GOut {
   let i = gidx(src, cx.fr, t.span);
   if i >= 0 {
      let kd = gkind(cx.fr, i);
      if kd == 0 { gfold(gval(cx.fr, i), t.span.end, at, 0, 0) }
      else if kd == 1 {
         let at1 = e_load(cx, at, slot_addr(cx, gval(cx.fr, i)));
         grun(glo(cx.fr, i), ghi(cx.fr, i), t.span.end, at1, 0, 0)
      }
      else if (kd == 4) || (kd == 5) { gen_proj_load(src, len, cx, at, t, i) }
      else { gerr(1) }
   }
   else {
      let cr = Table::lookup(src, cx.tb, t.span);
      if cr.kind != 2 { gerr(1) }
      else if cr.code != 1 { gerr(1) }
      else {
         let v = Eval::eval_const_init(src, len, cr.at, cx.tb, cr.code);
         if v.err != 0 { gerr(v.err) } else { gfold(v.value, t.span.end, at, 0, 0) }
      }
   }
}

// `Floor::read_bytes(0, R, LEN)` — the input. The fd folds to 0 (stdin is
// the one readable fd of the emitted world), the length folds within the
// carve (err 15 past it — Law 4, both directions), and the result is the
// kernel's own return law: -4095..len.
fn gen_qual_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int, t: Token) -> GOut {
   let pr = qual_at(src, len, pos, "Floor"::String, "read_bytes"::String);
   if pr < 0 { gerr(1) }
   else {
      let pl = Expect::kind(src, len, pr, 42);
      if pl < 0 { gerr(1) }
      else {
         let fd = gen_expr_at(src, len, pl, cx, at, d);
         if fd.err != 0 { fd }
         else if !fd.folded || (fd.value != 0) { gerr(1) }
         else {
            let pc = Expect::kind(src, len, fd.after, 53);
            let rt = Lexer::next_token(src, len, pc);
            if pc < 0 { gerr(1) }
            else {
               let ri = gidx(src, cx.fr, rt.span);
               if (ri < 0) || (gkind(cx.fr, ri) != 3) { gerr(1) }
               else {
                  let pc2 = Expect::kind(src, len, rt.span.end, 53);
                  if pc2 < 0 { gerr(1) }
                  else {
                     let ln = gen_expr_at(src, len, pc2, cx, fd.at, d);
                     if ln.err != 0 { ln }
                     else if !ln.folded { gerr(1) }
                     else if (ln.value < 1) || (ln.value > cx.k) { gerr(15) }
                     else {
                        let pe = Expect::kind(src, len, ln.after, 43);
                        if pe < 0 { gerr(1) }
                        else {
                           let at1 = e_read(cx, ln.at, Elf::DATA_VADDR, ln.value);
                           grun(0 - 4095, ln.value, pe, at1, gmax(fd.tmax, ln.tmax), reach_or(fd.reach, ln.reach))
                        }
                     }
                  }
               }
            }
         }
      }
   }
}

// `'(' inner ')::' 'Int'` and the grouping — told apart by lookahead, as
// in Eval. The widen accepts a narrow NUMBER const (Eval's mode-2 law:
// a number, not Int — already the exit width — and not bit) or the byte
// read `Bytes::at(R, IDX)`, whose index folds within the carve (err 15)
// and whose value is the byte's own width, 0..255. Reading a byte the
// input never wrote reads the zero the loader put there — both compilers'
// machines agree on that law, and the corpus pins it.
fn gen_group_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let t = Lexer::next_token(src, len, pos);
   let ba = qual_at(src, len, pos, "Bytes"::String, "at"::String);
   if ba >= 0 { gen_byte_at(src, len, ba, cx, at, d) }
   else if Lexer::kind_code(t.kind) == 1 {
      let p1 = Expect::kind(src, len, t.span.end, 43);
      let p2 = Expect::kind(src, len, p1, 50);
      let p3 = Expect::word(src, len, p2, "Int"::String);
      if p3 >= 0 { gen_widen_const(src, len, cx, at, t, p3) }
      else { gen_paren_at(src, len, pos, cx, at, d) }
   }
   else { gen_paren_at(src, len, pos, cx, at, d) }
}

fn gen_widen_const(src: Region, len: Int, cx: GCx, at: Int, t: Token, after: Int) -> GOut {
   let i = gidx(src, cx.fr, t.span);
   if i >= 0 { gerr(1) }
   else {
      let cr = Table::lookup(src, cx.tb, t.span);
      if cr.kind != 2 { gerr(1) }
      else if (!Table::is_number(cr.code) || (cr.code == 1)) || (cr.code == 12) { gerr(1) }
      else {
         let v = Eval::eval_const_init(src, len, cr.at, cx.tb, cr.code);
         if v.err != 0 { gerr(v.err) } else { gfold(v.value, after, at, 0, 0) }
      }
   }
}

// `Bytes::at(R, IDX)) :: Int` — `pos` stands after the `at` member; the
// closing of the widen (`')' '::' 'Int'`) is parsed here because the form
// exists only widened: a bare u8 never stands in an Int position (Law 4,
// the same law the narrow-const widening keeps).
fn gen_byte_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let pl = Expect::kind(src, len, pos, 42);
   let rt = Lexer::next_token(src, len, pl);
   if pl < 0 { gerr(1) }
   else {
      let ri = gidx(src, cx.fr, rt.span);
      if (ri < 0) || (gkind(cx.fr, ri) != 3) { gerr(1) }
      else {
         let pc = Expect::kind(src, len, rt.span.end, 53);
         if pc < 0 { gerr(1) }
         else {
            let ix = gen_expr_at(src, len, pc, cx, at, d);
            if ix.err != 0 { ix }
            else if !ix.folded { gerr(1) }
            else if (ix.value < 0) || (ix.value >= cx.k) { gerr(15) }
            else {
               let p1 = Expect::kind(src, len, ix.after, 43);
               let p2 = Expect::kind(src, len, p1, 43);
               let p3 = Expect::kind(src, len, p2, 50);
               let p4 = Expect::word(src, len, p3, "Int"::String);
               if p4 < 0 { gerr(1) }
               else {
                  let at1 = e_loadb(cx, ix.at, Elf::DATA_VADDR + ix.value);
                  grun(0, 255, p4, at1, ix.tmax, ix.reach)
               }
            }
         }
      }
   }
}

fn gen_paren_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   if cx.pd >= Eval::MAX_PD { gerr(8) }
   else {
      let inner = gen_expr_at(src, len, pos, gdeeper(cx), at, d);
      if inner.err != 0 { inner }
      else {
         let pr = Expect::kind(src, len, inner.after, 43);
         if pr < 0 { gerr(1) }
         else { GOut { err: 0, folded: inner.folded, value: inner.value, lo: inner.lo, hi: inner.hi, after: pr, at: inner.at, tmax: inner.tmax, reach: inner.reach, rl: 0 } }
      }
   }
}

// ── the call ──────────────────────────────────────────────────────────────

// One argument slot, in the caller's context at temp depth d + rt.
fn gen_arg_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int, rt: Int, first: Bool) -> GArg {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 43 {
      if first { GArg { err: 0, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: t.span.end, at: at, tmax: 0, reach: 0 } }
      else { GArg { err: 1, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, reach: 0 } }
   }
   else {
      let v = gen_expr_at(src, len, pos, cx, at, d + rt);
      if v.err != 0 { GArg { err: v.err, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, reach: 0 } }
      else {
         let atp = if v.folded { v.at } else { e_store(cx, v.at, temp_addr(cx, d + rt)) };
         let tm = if v.folded { v.tmax } else { gmax(v.tmax, (d + rt) + 1) };
         let tn = Lexer::next_token(src, len, v.after);
         let kn = Lexer::kind_code(tn.kind);
         if kn == 53 { GArg { err: 0, done: false, has: true, folded: v.folded, value: v.value, lo: v.lo, hi: v.hi, tidx: d + rt, after: tn.span.end, at: atp, tmax: tm, reach: v.reach } }
         else if kn == 43 { GArg { err: 0, done: true, has: true, folded: v.folded, value: v.value, lo: v.lo, hi: v.hi, tidx: d + rt, after: tn.span.end, at: atp, tmax: tm, reach: v.reach } }
         else { GArg { err: 1, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, reach: 0 } }
      }
   }
}

// Arguments left to right, four at most — Eval's own envelope.
fn gen_args_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GArgs {
   let s0 = gen_arg_at(src, len, pos, cx, at, d, 0, true);
   let a0 = push_garg(no_gargs(at), s0);
   if (a0.err != 0) || s0.done { a0 }
   else {
      let s1 = gen_arg_at(src, len, a0.after, cx, a0.at, d, a0.rt, false);
      let a1 = push_garg(a0, s1);
      if (a1.err != 0) || s1.done { a1 }
      else {
         let s2 = gen_arg_at(src, len, a1.after, cx, a1.at, d, a1.rt, false);
         let a2 = push_garg(a1, s2);
         if (a2.err != 0) || s2.done { a2 }
         else {
            let s3 = gen_arg_at(src, len, a2.after, cx, a2.at, d, a2.rt, false);
            let a3 = push_garg(a2, s3);
            if (a3.err != 0) || s3.done { a3 }
            else { push_garg(a3, GArg { err: 1, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, reach: 0 }) }
         }
      }
   }
}

// The callee's check frame: every param a runtime slot at its index —
// uniform, because the body is EMITTED once and instruction choice may not
// depend on a site (the header's law) — with the site's own intervals: a
// folded argument is the exact point [v, v].
fn callee_frame(ps: Params, ac: GArgs) -> GSlots {
   let f0 = gempty();
   let f1 = if ps.n > 0 { gbind(f0, Eval::param_span(ps, 0), 1, 0, 0 - 1, garg_lo(ac, 0), garg_hi(ac, 0)) } else { f0 };
   let f2 = if ps.n > 1 { gbind(f1, Eval::param_span(ps, 1), 1, 1, 0 - 1, garg_lo(ac, 1), garg_hi(ac, 1)) } else { f1 };
   let f3 = if ps.n > 2 { gbind(f2, Eval::param_span(ps, 2), 1, 2, 0 - 1, garg_lo(ac, 2), garg_hi(ac, 2)) } else { f2 };
   if ps.n > 3 { gbind(f3, Eval::param_span(ps, 3), 1, 3, 0 - 1, garg_lo(ac, 3), garg_hi(ac, 3)) } else { f3 }
}

// The standing law of THIS SLICE over the EMITTED call path: a list crosses
// no emitted boundary yet. Two facts, both derived. First, a list argument
// must never silently FOLD here: every emitted list local is `let mut` —
// runtime memory a store may have moved — so its literal no longer states
// the value, and Eval's literal-reading walk would hand the callee words
// the machine does not hold. Second, the real crossing is ORDINARY and
// already derived (docs/values.md: crossing a fn boundary is BY VALUE as an
// ordered word sequence): a list param becomes a FIELD of the callee's
// frame plex — res(row)/64 words at fixed addresses, the Σ-law one axis
// over, a scalar param's law widened — and `copy_args` copies the caller's
// element words into it, the site-dependence living in the call site's copy
// code exactly as it already does for a scalar argument. No descriptor, no
// indirection, nothing new — simply outside this slice's roster. Until that
// surface lands, a callee wearing a list parameter refuses at the site
// (err 1), and the PURE path, where every list is immutable and folded, is
// where a list crosses.
fn param_is_list(src: Region, len: Int, ps: Params, i: Int) -> Bool =
   (i < ps.n) && Eval::is_list_ty(src, len, Eval::param_ty(ps, i))

fn params_carry_list(src: Region, len: Int, ps: Params) -> Bool =
   (param_is_list(src, len, ps, 0) || param_is_list(src, len, ps, 1))
      || (param_is_list(src, len, ps, 2) || param_is_list(src, len, ps, 3))

// The folded frame for a call whose every argument folded — Eval's own
// Slots, so the body folds under Eval's own laws, verdict-identical.
fn folded_frame(ps: Params, ac: GArgs) -> Slots {
   let f0 = Eval::empty_frame();
   let f1 = if ps.n > 0 { Eval::bind(f0, Eval::param_span(ps, 0), garg_value(ac, 0)) } else { f0 };
   let f2 = if ps.n > 1 { Eval::bind(f1, Eval::param_span(ps, 1), garg_value(ac, 1)) } else { f1 };
   let f3 = if ps.n > 2 { Eval::bind(f2, Eval::param_span(ps, 2), garg_value(ac, 2)) } else { f2 };
   if ps.n > 3 { Eval::bind(f3, Eval::param_span(ps, 3), garg_value(ac, 3)) } else { f3 }
}

// The copy: parked arguments move into the callee's param slots only after
// every argument ran, then the one CALL. Folded arguments enter as
// immediates — they were never parked, never computed.
fn rec<4> copy_args(cx: GCx, at: Int, ac: GArgs, fbc: Int, i: Int) -> Int {
   if i >= ac.n { at }
   else {
      let pa = (Elf::DATA_VADDR + fbc) + (Emit::I64_SIZE * i);
      let at1 = if garg_folded(ac, i) { e_imm(cx, at, garg_value(ac, i)) } else { e_load(cx, at, temp_addr(cx, garg_tidx(ac, i))) };
      let at2 = e_store(cx, at1, pa);
      copy_args(cx, at2, ac, fbc, i + 1)
   }
}

// A call: folded through Eval when every argument folded; emitted
// otherwise. `pos` is just after the call's open paren, `cx` one nesting
// deeper. Under `ck` the callee body is walked AT THIS SITE with this
// site's intervals — the emitted body is site-independent, its value laws
// are proven per site, and the REACHED SET rides the same walk: this site
// adds the callee's own declaration bit, and the callee's walk hands back
// every bit it reached in turn, so one check walk states the whole set.
fn gen_call_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int, fr: FnRef, name: Span) -> GOut {
   let ac = gen_args_at(src, len, pos, cx, at, d);
   if ac.err != 0 { gerr(ac.err) }
   else if ac.n != fr.ps.n { gerr(11) }
   else if cx.call >= Eval::MAX_CALL { gerr(10) }
   else if cx.ck && Eval::params_dup(src, cx.tb, fr.ps) { gerr(9) }
   else if cx.ck && params_carry_list(src, len, fr.ps) { gerr(1) }
   else if ac.rt == 0 {
      let eo = Eval::eval_called_body(src, len, fr.body, cx.tb, folded_frame(fr.ps, ac), cx.call + 1);
      if eo.err != 0 { gerr(eo.err) }
      else { gfold(eo.value, ac.after, ac.at, ac.tmax, ac.reach) }
   }
   else {
      let ce = if cx.ck { gen_lets_at(src, len, fr.body, gcallee(cx, callee_frame(fr.ps, ac), 0, 0), 0, 0) } else { gerr(0 - 1) };
      if cx.ck && (ce.err != 0) { ce }
      else {
         let fi = fn_index(src, len, cx.sec, name);
         let fbc = if cx.wr { fb_of(cx.ly, cx.k, fi) } else { 0 };
         let at1 = copy_args(cx, ac.at, ac, fbc, 0);
         let rel = if cx.wr { toff_of(cx.ly, fi) - (at1 + Emit::CALL_SIZE) } else { 0 };
         let at2 = e_call(cx, at1, rel);
         let lo = if cx.ck { ce.lo } else { 0 };
         let hi = if cx.ck { ce.hi } else { 0 };
         // This site's callee, plus everything the callee's own walk reached.
         // A count or write walk enters no callee body, so `ce` is the empty
         // set there and the union is this site's bit alone.
         grun(lo, hi, ac.after, at2, ac.tmax,
            reach_or(reach_or(ac.reach, reach_bit(fi)), ce.reach))
      }
   }
}

// ── the choice — dead sides by shape, live sides by mode ──────────────────

// A negative skip position as a refusal — Eval's own mapping.
fn gskip(p: Int) -> GOut = if p == (0 - 2) { gerr(8) } else { gerr(1) }

// The branch refinement (check mode only): a condition that is EXACTLY
// `NAME cmp FOLDED` or `FOLDED cmp NAME`, NAME a runtime slot, narrows the
// slot's interval in each arm. A refinement that would empty the interval
// is dropped whole — sound, and free of the empty-interval algebra.
record Ref { found: Bool, slot: Int, tlo: Int, thi: Int, elo: Int, ehi: Int }

fn no_ref() -> Ref = Ref { found: false, slot: 0, tlo: 0, thi: 0, elo: 0, ehi: 0 }

fn clamp_ref(lo: Int, hi: Int, nlo: Int, nhi: Int) -> Iv =
   if nlo > nhi { iv_ok(lo, hi) } else { iv_ok(nlo, nhi) }

fn ref_then(code: Int, lo: Int, hi: Int, c: Int) -> Iv {
   if code == 1 { if c == Table::MIN_INT { iv_ok(lo, hi) } else { clamp_ref(lo, hi, lo, gmin(hi, c - 1)) } }
   else if code == 2 { clamp_ref(lo, hi, lo, gmin(hi, c)) }
   else if code == 3 { if c == Table::MAX_INT { iv_ok(lo, hi) } else { clamp_ref(lo, hi, gmax(lo, c + 1), hi) } }
   else if code == 4 { clamp_ref(lo, hi, gmax(lo, c), hi) }
   else if code == 5 { clamp_ref(lo, hi, gmax(lo, c), gmin(hi, c)) }
   else { iv_ok(lo, hi) }
}

fn ref_else(code: Int, lo: Int, hi: Int, c: Int) -> Iv {
   if code == 1 { clamp_ref(lo, hi, gmax(lo, c), hi) }
   else if code == 2 { if c == Table::MAX_INT { iv_ok(lo, hi) } else { clamp_ref(lo, hi, gmax(lo, c + 1), hi) } }
   else if code == 3 { clamp_ref(lo, hi, lo, gmin(hi, c)) }
   else if code == 4 { if c == Table::MIN_INT { iv_ok(lo, hi) } else { clamp_ref(lo, hi, lo, gmin(hi, c - 1)) } }
   else if code == 6 { clamp_ref(lo, hi, gmax(lo, c), gmin(hi, c)) }
   else { iv_ok(lo, hi) }
}

// `a cmp b` read as `b cmp' a` — the operand mirror.
fn flip_cmp(code: Int) -> Int {
   if code == 1 { 3 } else if code == 2 { 4 } else if code == 3 { 1 } else if code == 4 { 2 } else { code }
}

fn ref_of(cx: GCx, i: Int, code: Int, c: Int) -> Ref {
   let lo = glo(cx.fr, i);
   let hi = ghi(cx.fr, i);
   let t = ref_then(code, lo, hi, c);
   let e = ref_else(code, lo, hi, c);
   Ref { found: true, slot: i, tlo: t.lo, thi: t.hi, elo: e.lo, ehi: e.hi }
}

fn ref_probe(src: Region, len: Int, pos: Int, cx: GCx, d: Int) -> Ref {
   let t = Lexer::next_token(src, len, pos);
   let i = if Lexer::kind_code(t.kind) == 1 { gidx(src, cx.fr, t.span) } else { 0 - 1 };
   if (i >= 0) && (gkind(cx.fr, i) == 1) {
      let c = Eval::cmp_op_at(src, len, t.span.end);
      if c.code == 0 { no_ref() }
      else {
         let r = gen_expr_at(src, len, c.after, gcount(cx), 0, d);
         if (r.err != 0) || !r.folded { no_ref() }
         else {
            let nb = Lexer::next_token(src, len, r.after);
            if Lexer::kind_code(nb.kind) != 40 { no_ref() }
            else { ref_of(cx, i, c.code, r.value) }
         }
      }
   }
   else {
      let l = gen_expr_at(src, len, pos, gcount(cx), 0, d);
      if (l.err != 0) || !l.folded { no_ref() }
      else {
         let c = Eval::cmp_op_at(src, len, l.after);
         if c.code == 0 { no_ref() }
         else {
            let nt = Lexer::next_token(src, len, c.after);
            let j = if Lexer::kind_code(nt.kind) == 1 { gidx(src, cx.fr, nt.span) } else { 0 - 1 };
            if (j < 0) || (gkind(cx.fr, j) != 1) { no_ref() }
            else {
               let nb = Lexer::next_token(src, len, nt.span.end);
               if Lexer::kind_code(nb.kind) != 40 { no_ref() }
               else { ref_of(cx, j, flip_cmp(c.code), l.value) }
            }
         }
      }
   }
}

fn ref_then_cx(cx: GCx, rf: Ref) -> GCx =
   if rf.found { gwith(cx, gnarrow(cx.fr, rf.slot, rf.tlo, rf.thi)) } else { cx }

fn ref_else_cx(cx: GCx, rf: Ref) -> GCx =
   if rf.found { gwith(cx, gnarrow(cx.fr, rf.slot, rf.elo, rf.ehi)) } else { cx }

// `cond '{' expr '}' 'else' arm` from just after the `if`, `cx` one level
// deeper. A folded condition selects ONE side and the other is judged by
// shape alone, emitting nothing — the fold is the proof, dead code has no
// bytes. A runtime condition emits both arms around jz/jmp, and each jump's
// span is the Σ its arm's own rows state: the row is reserved before the arm
// runs and completed after it (`e_mark`/`e_fix`), never re-derived by a
// second walk of the same source.
fn gen_if_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let rf = if cx.ck { ref_probe(src, len, pos, cx, d) } else { no_ref() };
   let c = gen_cond_at(src, len, pos, cx, at, d);
   if c.err != 0 { c }
   else {
      let pb = Expect::kind(src, len, c.after, 40);
      if pb < 0 { gerr(1) }
      else if c.folded {
         if c.value == 1 {
            let th = gen_expr_at(src, len, pb, cx, c.at, d);
            if th.err != 0 { th }
            else {
               let pc = Expect::kind(src, len, th.after, 41);
               let pl = Expect::kind(src, len, pc, 137);
               if pl < 0 { gerr(1) }
               else {
                  let dd = Eval::skip_else(src, len, pl);
                  if dd < 0 { gskip(dd) }
                  else { GOut { err: 0, folded: th.folded, value: th.value, lo: th.lo, hi: th.hi, after: dd, at: th.at, tmax: gmax(c.tmax, th.tmax), reach: reach_or(c.reach, th.reach), rl: 0 } }
               }
            }
         }
         else {
            let dd = Eval::skip_expr(src, len, pb);
            if dd < 0 { gskip(dd) }
            else {
               let pc = Expect::kind(src, len, dd, 41);
               let pl = Expect::kind(src, len, pc, 137);
               if pl < 0 { gerr(1) }
               else {
                  let el = gen_else_at(src, len, pl, cx, c.at, d);
                  if el.err != 0 { el }
                  else { GOut { err: 0, folded: el.folded, value: el.value, lo: el.lo, hi: el.hi, after: el.after, at: el.at, tmax: gmax(c.tmax, el.tmax), reach: reach_or(c.reach, el.reach), rl: 0 } }
               }
            }
         }
      }
      else {
         let at1 = e_test(cx, c.at);
         let jzr = e_mark(cx);
         let at2 = e_jz(cx, at1, 0);
         let th = gen_expr_at(src, len, pb, ref_then_cx(cx, rf), at2, d);
         if th.err != 0 { th }
         else {
            let that = if th.folded { e_imm(cx, th.at, th.value) } else { th.at };
            let pc = Expect::kind(src, len, th.after, 41);
            let pl = Expect::kind(src, len, pc, 137);
            if pl < 0 { gerr(1) }
            else {
               let jmpr = e_mark(cx);
               let at3 = e_jmp(cx, that, 0);
               // The then arm's rows plus the jump over the else arm: the
               // stream stated both lengths as it took them.
               e_fix(cx, jzr, Ir::OP_JZ, at3 - at2);
               let el = gen_else_at(src, len, pl, ref_else_cx(cx, rf), at3, d);
               if el.err != 0 { el }
               else {
                  let elat = if el.folded { e_imm(cx, el.at, el.value) } else { el.at };
                  e_fix(cx, jmpr, Ir::OP_JMP, elat - at3);
                  grun(gmin(th.lo, el.lo), gmax(th.hi, el.hi), el.after, elat,
                     gmax(c.tmax, gmax(th.tmax, el.tmax)), reach_or(reach_or(c.reach, th.reach), el.reach))
               }
            }
         }
      }
   }
}

fn gen_else_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 136 {
      if cx.pd >= Eval::MAX_PD { gerr(8) }
      else { gen_if_at(src, len, t.span.end, gdeeper(cx), at, d) }
   }
   else {
      let pb = Expect::kind(src, len, pos, 40);
      if pb < 0 { gerr(1) }
      else {
         let r = gen_expr_at(src, len, pb, cx, at, d);
         if r.err != 0 { r }
         else {
            let pc = Expect::kind(src, len, r.after, 41);
            if pc < 0 { gerr(1) }
            else { GOut { err: 0, folded: r.folded, value: r.value, lo: r.lo, hi: r.hi, after: pc, at: r.at, tmax: r.tmax, reach: r.reach, rl: 0 } }
         }
      }
   }
}

// ── the condition tiers — 0 and 1 in rax, short circuits as jumps ─────────

fn gen_cond_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let l = gen_cand_at(src, len, pos, cx, at, d);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      if !Eval::glyph2_is(src, t, 124, 124) { l }
      else if l.folded {
         if l.value == 1 {
            let dd = Eval::skip_cand(src, len, t.span.end);
            if dd < 0 { gskip(dd) } else { gfold(1, dd, l.at, l.tmax, l.reach) }
         }
         else { gen_cand_at(src, len, t.span.end, cx, l.at, d) }
      }
      else {
         let at1 = e_test(cx, l.at);
         let jnzr = e_mark(cx);
         let at2 = e_jnz(cx, at1, 0);
         let r = gen_cand_at(src, len, t.span.end, cx, at2, d);
         if r.err != 0 { r }
         else {
            let rat = if r.folded { e_imm(cx, r.at, r.value) } else { r.at };
            e_fix(cx, jnzr, Ir::OP_JNZ, rat - at2);
            grun(0, 1, r.after, rat, gmax(l.tmax, r.tmax), reach_or(l.reach, r.reach))
         }
      }
   }
}

fn gen_cand_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let l = gen_cprim_at(src, len, pos, cx, at, d);
   if l.err != 0 { l }
   else {
      let t = Lexer::next_token(src, len, l.after);
      if !Eval::glyph2_is(src, t, 38, 38) { l }
      else if l.folded {
         if l.value == 0 {
            let dd = Eval::skip_cprim(src, len, t.span.end);
            if dd < 0 { gskip(dd) } else { gfold(0, dd, l.at, l.tmax, l.reach) }
         }
         else { gen_cprim_at(src, len, t.span.end, cx, l.at, d) }
      }
      else {
         let at1 = e_test(cx, l.at);
         let jzr = e_mark(cx);
         let at2 = e_jz(cx, at1, 0);
         let r = gen_cprim_at(src, len, t.span.end, cx, at2, d);
         if r.err != 0 { r }
         else {
            let rat = if r.folded { e_imm(cx, r.at, r.value) } else { r.at };
            e_fix(cx, jzr, Ir::OP_JZ, rat - at2);
            grun(0, 1, r.after, rat, gmax(l.tmax, r.tmax), reach_or(l.reach, r.reach))
         }
      }
   }
}

// The comparison combiner — the binop discipline under cmp_set, result a
// truth word. A comparison never overflows and never traps: no value law.
fn gen_cmp_tail(src: Region, len: Int, rp: Int, cx: GCx, d: Int, l: GOut, code: Int) -> GOut {
   if l.folded {
      let r = gen_expr_at(src, len, rp, cx, l.at, d);
      if r.err != 0 { r }
      else if r.folded { gfold(Eval::compare(code, l.value, r.value), r.after, r.at, gmax(l.tmax, r.tmax), reach_or(l.reach, r.reach)) }
      else {
         let at1 = e_rcx(cx, r.at);
         let at2 = e_imm(cx, at1, l.value);
         let at3 = e_cmp(cx, at2, code);
         grun(0, 1, r.after, at3, gmax(l.tmax, r.tmax), reach_or(l.reach, r.reach))
      }
   }
   else {
      let at1 = e_store(cx, l.at, temp_addr(cx, d));
      let r = gen_expr_at(src, len, rp, cx, at1, d + 1);
      if r.err != 0 { r }
      else {
         let at2 = if r.folded { e_imm2(cx, r.at, r.value) } else { e_rcx(cx, r.at) };
         let at3 = e_load(cx, at2, temp_addr(cx, d));
         let at4 = e_cmp(cx, at3, code);
         grun(0, 1, r.after, at4, gmax(gmax(l.tmax, r.tmax), d + 1), reach_or(l.reach, r.reach))
      }
   }
}

fn gen_cprim_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let t = Lexer::next_token(src, len, pos);
   if Eval::op_char(src, t) == 33 {
      let v = gen_tatom_at(src, len, t.span.end, cx, at, d);
      if v.err != 0 { v }
      else if v.folded { gfold(1 - v.value, v.after, v.at, v.tmax, v.reach) }
      else {
         let at1 = e_not(cx, v.at);
         grun(0, 1, v.after, at1, v.tmax, v.reach)
      }
   }
   else {
      let e = Eval::skip_expr(src, len, pos);
      if e < 0 {
         if Lexer::kind_code(t.kind) != 42 { gerr(1) }
         else { gen_tatom_at(src, len, pos, cx, at, d) }
      }
      else {
         let c = Eval::cmp_op_at(src, len, e);
         if c.code == 0 { gen_tatom_at(src, len, pos, cx, at, d) }
         else {
            let l = gen_expr_at(src, len, pos, cx, at, d);
            if l.err != 0 { l }
            else { gen_cmp_tail(src, len, c.after, cx, d, l, c.code) }
         }
      }
   }
}

fn gen_tatom_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let t = Lexer::next_token(src, len, pos);
   let k = Lexer::kind_code(t.kind);
   if k == 140 { gfold(1, t.span.end, at, 0, 0) }
   else if k == 141 { gfold(0, t.span.end, at, 0, 0) }
   else if k == 1 {
      let eo = Eval::eval_truth(src, len, pos, cx.tb);
      if eo.err != 0 { gerr(eo.err) } else { gfold(eo.value, eo.after, at, 0, 0) }
   }
   else if k != 42 { gerr(1) }
   else if cx.pd >= Eval::MAX_PD { gerr(8) }
   else {
      let inner = gen_cond_at(src, len, t.span.end, gdeeper(cx), at, d);
      if inner.err != 0 { inner }
      else {
         let pr = Expect::kind(src, len, inner.after, 43);
         if pr < 0 { gerr(1) }
         else { GOut { err: 0, folded: inner.folded, value: inner.value, lo: inner.lo, hi: inner.hi, after: pr, at: inner.at, tmax: inner.tmax, reach: inner.reach, rl: 0 } }
      }
   }
}

// ── bodies — lets bind, the tail lands in rax ─────────────────────────────

fn gdup(src: Region, cx: GCx, sp: Span) -> Bool =
   (gidx(src, cx.fr, sp) >= 0) || Table::has(src, cx.tb, sp)

record LetStep { err: Int, is_let: Bool, pos: Int, at: Int, tmax: Int, reach: Int, fr: GSlots }

fn let_err(e: Int, fr: GSlots) -> LetStep =
   LetStep { err: e, is_let: false, pos: 0, at: 0, tmax: 0, reach: 0, fr: fr }

// One `let BINDER '=' expr ';'`. The binder is `Eval::binder_at`'s ONE walk —
// the very walk the grammatical skip and registration read — so an annotation
// is a POSITION this pass reads and never a grammar it respells (Law 2), and
// the emitted path admits exactly the binders the fold does. What the
// annotation names decides which law binds: a list row and a record row are
// MEMORY, and everything else is one value.
fn gen_let_step(src: Region, len: Int, pos: Int, cx: GCx, at: Int, nl: Int) -> LetStep {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 128 { LetStep { err: 0, is_let: false, pos: pos, at: at, tmax: 0, reach: 0, fr: cx.fr } }
   else if nl >= Eval::MAX_LETS { let_err(14, cx.fr) }
   else {
      let mt = Lexer::next_token(src, len, t.span.end);
      let mu = Lexer::kind_code(mt.kind) == 129;
      let nm = Lexer::next_token(src, len, if mu { mt.span.end } else { t.span.end });
      let b = Eval::binder_at(src, len, t.span.end);
      let pe = Expect::kind(src, len, b.after, 59);
      if Lexer::kind_code(nm.kind) != 1 { let_err(1, cx.fr) }
      else if pe < 0 { let_err(1, cx.fr) }
      else if !mu { gen_val_let(src, len, cx, at, nm.span, b.ty, pe) }
      // A mutable binder's annotation is mandatory in `binder_at` itself, so
      // `pe` already refused where it is missing; this is that walk's own
      // defensive refusal, never a second law.
      else if b.ty < 0 { let_err(1, cx.fr) }
      else if Eval::is_list_ty(src, len, b.ty) { gen_list_let(src, len, cx, at, nm.span, b.ty, pe) }
      else { gen_rec_let(src, len, cx, at, nm.span, b.ty, pe) }
   }
}

// The binding of one VALUE, annotated or not, by ONE law: the initializer is
// walked, and where the binder declares a type the value MEETS it — both
// ends of its interval inside the declared width, both directions, err 3
// otherwise. That is `Eval::eval_ty_let_at`'s law over an emitted binding,
// and admitting an annotation on one path while refusing it on the other
// would be the per-type carve-out Law 2 forbids. A spelling no NUMBER roster
// carries — a list type's head above all — is no value binder at all (err 1),
// which is where the memory binders' own refusal already stood.
//
// An UNANNOTATED binder declares the fold word — `Int`, code 1 — which is
// every value this path carries, so the same one law measures it and no arm
// stands beside that either.
//
// A folded value binds without memory; a runtime value takes the next slot
// and is stored (over-written, never freed).
fn gen_val_let(src: Region, len: Int, cx: GCx, at: Int, nm: Span, ty: Int, pe: Int) -> LetStep {
   let code = if ty < 0 { 1 } else { Eval::ty_word_at(src, len, ty).code };
   if !Table::is_number(code) { let_err(1, cx.fr) }
   else {
      let v = gen_expr_at(src, len, pe, cx, at, 0);
      if v.err != 0 { let_err(v.err, cx.fr) }
      else {
         let ps = Expect::kind(src, len, v.after, 52);
         if ps < 0 { let_err(1, cx.fr) }
         else if !(Table::fit_ok(code, v.lo) && Table::fit_ok(code, v.hi)) { let_err(3, cx.fr) }
         else if gdup(src, cx, nm) { let_err(9, cx.fr) }
         else if v.folded {
            LetStep { err: 0, is_let: true, pos: ps, at: v.at, tmax: v.tmax, reach: v.reach, fr: gbind(cx.fr, nm, 0, v.value, 0 - 1, v.value, v.value) }
         }
         else {
            let idx = grt(cx.tb, cx.fr);
            let at2 = e_store(cx, v.at, slot_addr(cx, idx));
            LetStep { err: 0, is_let: true, pos: ps, at: at2, tmax: v.tmax, reach: v.reach, fr: gbind(cx.fr, nm, 1, idx, 0 - 1, v.lo, v.hi) }
         }
      }
   }
}

// `let mut NAME ':' T '=' T { … } ';'` — the bootstrap's own mutable-local
// spelling, read from the two positions the binder walk answered: `ty` where
// the declared type stands and `pe` just after the `=`. The local takes
// `words(T)` words of
// the plex at the next free word; the literal is judged by the fold's ONE
// law and then laid at the table's own offsets; and the binding carries the
// ROW, never a copy of the fields. The type is MANIFEST because the size is
// read off a declared row — a size is never inferred from a value (Law 1).
fn gen_rec_let(src: Region, len: Int, cx: GCx, at: Int, nm: Span, ty: Int, pe: Int) -> LetStep {
   let row = Table::index_of(src, cx.tb, Lexer::next_token(src, len, ty).span);
   let e = Table::row_of(cx.tb, row);
   if row < 0 { let_err(1, cx.fr) }
   else if e.kind != 4 { let_err(1, cx.fr) }
   else if rec_words(e.size) < 0 { let_err(1, cx.fr) }
   else if Eval::lit_row_at(src, len, cx.tb, pe) != row { let_err(1, cx.fr) }
   else {
      let pb = Expect::kind(src, len, Lexer::next_token(src, len, pe).span.end, 40);
      let chk = Eval::fold_lit_at(src, len, cx.tb, e, pb);
      if pb < 0 { let_err(1, cx.fr) }
      else if chk.err != 0 { let_err(chk.err, cx.fr) }
      else {
         let ps = Expect::kind(src, len, chk.after, 52);
         if ps < 0 { let_err(1, cx.fr) }
         else if gdup(src, cx, nm) { let_err(9, cx.fr) }
         else {
            let base = grt(cx.tb, cx.fr);
            let ly = gen_lit_at(src, len, cx, at, e, pb, base);
            if ly.err != 0 { let_err(ly.err, cx.fr) }
            else {
               LetStep { err: 0, is_let: true, pos: ps, at: ly.at, tmax: 0, reach: 0,
                  fr: gbind(cx.fr, nm, 4, base, row, ly.lo, ly.hi) }
            }
         }
      }
   }
}

// `let mut NAME ':' 'List' '<' T ',' N '>' '=' '[' … ']' ';'` — the same
// binder one axis over, and every line of it the record binder's with the
// element roster read where the field roster stands. The row is the one
// `Eval::register` already made from this very annotation; the literal is
// judged against THAT row by the fold's ONE law (`Eval::fold_list_at`) and
// then laid; and the binding carries the ROW and its first ELEMENT word.
//
// The local takes the RESERVATION's words, never the literal's: the bound is
// a maximum, so the words past the literal are laid ZERO and the binding's
// ONE interval joins that zero — the same number the fold answers for an
// element inside the bound the literal never wrote.
fn gen_list_let(src: Region, len: Int, cx: GCx, at: Int, nm: Span, ty: Int, pe: Int) -> LetStep {
   let lt = Eval::list_ty_at(src, len, ty);
   if lt.err != 0 { let_err(lt.err, cx.fr) }
   else if !Eval::list_ty_ok(src, cx.tb, lt) { let_err(1, cx.fr) }
   else {
      let row = Table::list_index(cx.tb, Eval::list_erow(src, cx.tb, lt), lt.n);
      let pb = Expect::kind(src, len, pe, 44);
      if (row < 0) || (pb < 0) { let_err(1, cx.fr) }
      else {
         let e = Table::row_of(cx.tb, row);
         let chk = Eval::fold_list_at(src, len, cx.tb, e, pb);
         if chk.err != 0 { let_err(chk.err, cx.fr) }
         else if rec_words(Table::list_res(cx.tb, e)) < 0 { let_err(1, cx.fr) }
         else {
            let ps = Expect::kind(src, len, chk.after, 52);
            if ps < 0 { let_err(1, cx.fr) }
            else if gdup(src, cx, nm) { let_err(9, cx.fr) }
            else {
               let base = grt(cx.tb, cx.fr);
               let ly = gen_elems(src, len, cx, at, e, pb, base, chk.value, 0, Table::MAX_INT, Table::MIN_INT);
               if ly.err != 0 { let_err(ly.err, cx.fr) }
               else {
                  LetStep { err: 0, is_let: true, pos: ps, at: ly.at, tmax: 0, reach: 0,
                     fr: gbind(cx.fr, nm, 5, base, row, ly.lo, ly.hi) }
               }
            }
         }
      }
   }
}

// ── the store statements — `PATH with mut <expr>;` between lets and tail ──
// A store has no value: it is a STATEMENT, and what it hands on is the frame
// whose local now also carries the stored value's interval.

record Stores { err: Int, pos: Int, at: Int, tmax: Int, reach: Int, fr: GSlots }

fn store_err(e: Int, fr: GSlots) -> Stores =
   Stores { err: e, pos: 0, at: 0, tmax: 0, reach: 0, fr: fr }

// ONE store: the path resolves against the table and the value lands at THAT
// word — the same address a load of the same path reads, spelled once
// (`gtarget_at`), whichever projection reaches it. The local's interval JOINS
// the stored value's, which is what makes every later load of any of its
// words sound.
fn gen_store_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int) -> Stores {
   let hd = Lexer::next_token(src, len, pos);
   let i = gidx(src, cx.fr, hd.span);
   if i < 0 { store_err(1, cx.fr) }
   else {
      let p = gtarget_at(src, len, hd.span.end, cx, at, i);
      if p.err != 0 { store_err(p.err, cx.fr) }
      else {
         let pm = Expect::kind(src, len, Expect::kind(src, len, p.after, 142), 129);
         if pm < 0 { store_err(1, cx.fr) }
         else {
            let v = gen_expr_at(src, len, pm, cx, p.at, 0);
            if v.err != 0 { store_err(v.err, cx.fr) }
            else {
               let ps = Expect::kind(src, len, v.after, 52);
               if ps < 0 { store_err(1, cx.fr) }
               else {
                  let a1 = if v.folded { e_imm(cx, v.at, v.value) } else { v.at };
                  let a2 = e_store(cx, a1, slot_addr(cx, p.word));
                  Stores { err: 0, pos: ps, at: a2, tmax: v.tmax, reach: v.reach,
                     fr: gnarrow(cx.fr, i, gmin(glo(cx.fr, i), v.lo), gmax(ghi(cx.fr, i), v.hi)) }
               }
            }
         }
      }
   }
}

// Zero or more stores. rec<4>: the store envelope guards BEFORE the
// recursion it protects, as the let envelope does; a fifth is err 18, the
// number `Eval::skip_stores` refuses with as -4.
fn rec<4> gen_stores_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, ns: Int) -> Stores {
   if Eval::store_path_at(src, len, pos) < 0 {
      Stores { err: 0, pos: pos, at: at, tmax: 0, reach: 0, fr: cx.fr }
   }
   else if ns >= Eval::MAX_STORES { store_err(18, cx.fr) }
   else {
      let s = gen_store_at(src, len, pos, cx, at);
      if s.err != 0 { s }
      else {
         let r = gen_stores_at(src, len, s.pos, gwith(cx, s.fr), s.at, ns + 1);
         if r.err != 0 { r }
         else { Stores { err: 0, pos: r.pos, at: r.at, tmax: gmax(s.tmax, r.tmax), reach: reach_or(s.reach, r.reach), fr: r.fr } }
      }
   }
}

// The stores and then the tail — the body's one closing step, shared by a
// helper body and by main's (main's release statement stands between them).
fn gen_stores_tail(src: Region, len: Int, pos: Int, cx: GCx, at: Int, rel: Bool, cv: Carve) -> GOut {
   let st = gen_stores_at(src, len, pos, cx, at, 0);
   if st.err != 0 { gerr(st.err) }
   else {
      let cx2 = gwith(cx, st.fr);
      let mm = if rel { munmap_at(src, len, cx.tb, st.pos, cv.base, cv.kname) } else { 0 - 1 };
      if mm == (0 - 2) { gerr(1) }
      else {
         let tp = if mm >= 0 { mm } else { st.pos };
         let r = gen_tail_at(src, len, tp, cx2, st.at);
         if r.err != 0 { r }
         else {
            GOut { err: 0, folded: r.folded, value: r.value, lo: r.lo, hi: r.hi, after: r.after,
               at: r.at, tmax: gmax(st.tmax, r.tmax), reach: reach_or(st.reach, r.reach), rl: r.rl }
         }
      }
   }
}

// The tail: its value ends in rax whatever its kind — a folded tail is one
// immediate, a runtime tail is already there.
fn gen_tail_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int) -> GOut {
   let e = gen_expr_at(src, len, pos, cx, at, 0);
   if e.err != 0 { e }
   else {
      let eat = if e.folded { e_imm(cx, e.at, e.value) } else { e.at };
      GOut { err: 0, folded: e.folded, value: e.value, lo: e.lo, hi: e.hi, after: e.after, at: eat, tmax: e.tmax, reach: e.reach, rl: grt(cx.tb, cx.fr) }
   }
}

// A helper body: `let* tail`. The whole-body verdict carries the body's
// runtime slot count (`rl`, params included) and temp high-water — the
// frame measure IS this walk (Law 4: measured, never capped).
fn gen_lets_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, nl: Int) -> GOut {
   let s = gen_let_step(src, len, pos, cx, at, nl);
   if s.err != 0 { gerr(s.err) }
   else if !s.is_let { gen_stores_tail(src, len, pos, cx, at, false, no_carve()) }
   else {
      let r = gen_lets_at(src, len, s.pos, gwith(cx, s.fr), s.at, nl + 1);
      if r.err != 0 { r }
      else { GOut { err: 0, folded: r.folded, value: r.value, lo: r.lo, hi: r.hi, after: r.after, at: r.at, tmax: gmax(s.tmax, r.tmax), reach: reach_or(s.reach, r.reach), rl: r.rl } }
   }
}

// Main's body past the carve: lets, at most one munmap release, the tail.
// rec<4>: the let envelope guards before each recursion, as in skip_lets.
fn rec<4> gen_main_lets(src: Region, len: Int, pos: Int, cx: GCx, at: Int, nl: Int, cv: Carve) -> GOut {
   let s = gen_let_step(src, len, pos, cx, at, nl);
   if s.err != 0 { gerr(s.err) }
   else if s.is_let {
      let r = gen_main_lets(src, len, s.pos, gwith(cx, s.fr), s.at, nl + 1, cv);
      if r.err != 0 { r }
      else { GOut { err: 0, folded: r.folded, value: r.value, lo: r.lo, hi: r.hi, after: r.after, at: r.at, tmax: gmax(s.tmax, r.tmax), reach: reach_or(s.reach, r.reach), rl: r.rl } }
   }
   else { gen_stores_tail(src, len, pos, cx, at, true, cv) }
}

// ── the pipeline — check, measure, write, seal ────────────────────────────

fn params_frame(ps: Params) -> GSlots {
   let f0 = gempty();
   let f1 = if ps.n > 0 { gbind(f0, Eval::param_span(ps, 0), 1, 0, 0 - 1, 0, 0) } else { f0 };
   let f2 = if ps.n > 1 { gbind(f1, Eval::param_span(ps, 1), 1, 1, 0 - 1, 0, 0) } else { f1 };
   let f3 = if ps.n > 2 { gbind(f2, Eval::param_span(ps, 2), 1, 2, 0 - 1, 0, 0) } else { f2 };
   if ps.n > 3 { gbind(f3, Eval::param_span(ps, 3), 1, 3, 0 - 1, 0, 0) } else { f3 }
}

fn gcx_of(sec: Int, tb: Table, k: Int, ck: Bool, wr: Bool, out: Region, ir: Region, fb: Int, ns: Int, fr: GSlots, ly: Lay) -> GCx =
   GCx { sec: sec, tb: tb, k: k, ck: ck, wr: wr, out: out, ir: ir, fb: fb, ns: ns, fr: fr, call: 0, pd: 0, ly: ly }
