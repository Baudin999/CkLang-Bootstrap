mod Gen

// The code generator — the INPUT vertical. The law lives in Gen.ckh; this
// file is its machine. The discipline is Eval's, extended one axis: the
// walk carries a byte position in SOURCE and a byte position in TEXT; a
// NAME resolves in the coherence table Recognize registered, and everything
// else each fn re-derives in place — no token buffer, no node table, no
// fixup list (Law 1). Count and write are ONE walk under
// `wr`: with `wr` false every emission helper advances the text position
// by its op's declared size; with `wr` true it also lays the bytes. The
// value laws run only under `ck` (the check pass): instruction selection
// depends on syntactic FOLDEDNESS alone, never on an interval, so the
// check, count and write walks of one body take identical paths and the
// declared size IS the emitted size (Law 4; the tests assert it).
//
// Modes over one walk:
//    check   ck=true,  wr=false   value laws, per-call-site, recurses callees
//    count   ck=false, wr=false   sizes, slot counts, temp high-water
//    write   ck=false, wr=true    bytes; if-branch sizes by count sub-walks
//
// The error table is the shared one (Eval.ckh); this module adds row 15:
// a carve, read length or byte index outside its declared envelope.

record GOut {
   err: Int,
   folded: Bool,
   value: Int,
   lo: Int, hi: Int,
   after: Int,
   at: Int,
   tmax: Int,
   hit: Bool,
   rl: Int,
}

// ── outcomes ──────────────────────────────────────────────────────────────

fn gerr(e: Int) -> GOut =
   GOut { err: e, folded: false, value: 0, lo: 0, hi: 0, after: 0, at: 0, tmax: 0, hit: false, rl: 0 }

fn gfold(v: Int, after: Int, at: Int, tm: Int, hit: Bool) -> GOut =
   GOut { err: 0, folded: true, value: v, lo: v, hi: v, after: after, at: at, tmax: tm, hit: hit, rl: 0 }

fn grun(lo: Int, hi: Int, after: Int, at: Int, tm: Int, hit: Bool) -> GOut =
   GOut { err: 0, folded: false, value: 0, lo: lo, hi: hi, after: after, at: at, tmax: tm, hit: hit, rl: 0 }

fn gmax(a: Int, b: Int) -> Int = if a > b { a } else { b }

fn gmin(a: Int, b: Int) -> Int = if a < b { a } else { b }

// ── the frame: 4 params + 4 lets, kinds beside values ─────────────────────
// kind 0: a folded NUMBER — the compiler's value, no memory (Law 1).
// kind 1: a runtime NUMBER — `v` is its slot index, [lo, hi] its interval.
// kind 2: the carve base — an address, and an address is not a value
//         (docs/sizes.md), so any NUMBER position naming it is err 1.
// kind 3: the region — `v` is the carve size k; same non-value law.
// kind 4: a runtime RECORD local — `v` its FIRST word's slot index, `r` its
//         coherence-table row, and [lo, hi] ONE interval over all of its
//         leaf words: the join of its literal's leaves and of every value
//         stored into it. A binding carries the ROW, never a copy of the
//         fields — the law the table's own rows keep (Eval::Slots.r).
//
// `r` is -1 for every other kind: a number is not a row.

record GSlots {
   n: Int,
   s0: Span, k0: Int, v0: Int, r0: Int, l0: Int, h0: Int,
   s1: Span, k1: Int, v1: Int, r1: Int, l1: Int, h1: Int,
   s2: Span, k2: Int, v2: Int, r2: Int, l2: Int, h2: Int,
   s3: Span, k3: Int, v3: Int, r3: Int, l3: Int, h3: Int,
   s4: Span, k4: Int, v4: Int, r4: Int, l4: Int, h4: Int,
   s5: Span, k5: Int, v5: Int, r5: Int, l5: Int, h5: Int,
   s6: Span, k6: Int, v6: Int, r6: Int, l6: Int, h6: Int,
   s7: Span, k7: Int, v7: Int, r7: Int, l7: Int, h7: Int,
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
// local is its row's own Σ-size, and a folded value is none at all (Law 1:
// a value the compiler computed does not exist at run time).
fn slot_words(tb: Table, f: GSlots, i: Int) -> Int {
   let k = gkind(f, i);
   if k == 1 { 1 }
   else if k == 4 { gmax(0, rec_words(Table::row_of(tb, grow(f, i)).size)) }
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

// A field-addressed LOAD: the path resolved against the table, the word it
// names loaded out of the frame. The interval is the local's own — ONE
// interval over its leaf words, so the proof is sound whichever word the
// path names and STRICT where the words differ. Strict is lawful, lax is
// not (Gen.ckh: soundness is exact, precision is the ratchet).
fn gen_field_load(src: Region, len: Int, cx: GCx, at: Int, t: Token, i: Int) -> GOut {
   let p = gpath_at(src, len, t.span.end, cx, grow(cx.fr, i), gval(cx.fr, i), 0);
   if p.err != 0 { gerr(p.err) }
   else {
      let at1 = e_load(cx, at, slot_addr(cx, p.word));
      grun(glo(cx.fr, i), ghi(cx.fr, i), p.after, at1, 0, false)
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

// ── the layout — computed once in the pipeline, read by the write walk ────
// Per fn (main included at its index): whether it is EMITTED (reached by a
// runtime call from main — the reach the check walk computes), its frame
// words, its slot count, its body's text size. Main's own row is all
// zeros: its frame sits first at plex offset k and its text at offset 0,
// both spelled by the layout formulas, never twice.

record LayFn { em: Bool, w: Int, ns: Int, ts: Int }

record Lay {
   tmain: Int, wmain: Int, nsm: Int,
   e0: Bool, w0: Int, n0: Int, t0: Int,
   e1: Bool, w1: Int, n1: Int, t1: Int,
   e2: Bool, w2: Int, n2: Int, t2: Int,
   e3: Bool, w3: Int, n3: Int, t3: Int,
   e4: Bool, w4: Int, n4: Int, t4: Int,
   e5: Bool, w5: Int, n5: Int, t5: Int,
   e6: Bool, w6: Int, n6: Int, t6: Int,
   e7: Bool, w7: Int, n7: Int, t7: Int,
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

// ── the walk context ──────────────────────────────────────────────────────
// `sec` is where the decl section starts — the ORDERED walks (nth_fn,
// fn_index, the carve prologue) begin there; `tb` is the coherence table
// Recognize registered, where every NAME resolves.
// `k` is the carve size; `fb` this body's frame base as a plex offset and
// `ns` its slot count (params + runtime lets), both meaningful under `wr`
// only — a temp t lives at fb + I64_SIZE·(ns + t), a slot i at
// fb + I64_SIZE·i. `q` is
// the reach query: under `ck` a runtime call to the fn `q` names sets
// `hit`, transitively, which is how the emitted set is computed without a
// table (the walk IS the table).

record GCx {
   sec: Int,
   tb: Table,
   k: Int,
   ck: Bool,
   wr: Bool,
   out: Region,
   ir: Region,
   fb: Int,
   ns: Int,
   fr: GSlots,
   call: Int,
   pd: Int,
   q: Span,
   ly: Lay,
}

fn gdeeper(cx: GCx) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: cx.ck, wr: cx.wr, out: cx.out, ir: cx.ir, fb: cx.fb, ns: cx.ns, fr: cx.fr, call: cx.call, pd: cx.pd + 1, q: cx.q, ly: cx.ly }

fn gwith(cx: GCx, fr: GSlots) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: cx.ck, wr: cx.wr, out: cx.out, ir: cx.ir, fb: cx.fb, ns: cx.ns, fr: fr, call: cx.call, pd: cx.pd, q: cx.q, ly: cx.ly }

// The callee's context: a fresh expression at one more call level. Under
// `wr` the callee frame's own base and slot count replace the caller's.
fn gcallee(cx: GCx, fr: GSlots, fb: Int, ns: Int) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: cx.ck, wr: cx.wr, out: cx.out, ir: cx.ir, fb: fb, ns: ns, fr: fr, call: cx.call + 1, pd: 0, q: cx.q, ly: cx.ly }

// The same walk, silenced to a count: if-branch sizing under `wr` re-walks
// the branch with the writes off — one nesting of walk-in-walk, never two
// (a count walk launches no walk of its own).
fn gcount(cx: GCx) -> GCx =
   GCx { sec: cx.sec, tb: cx.tb, k: cx.k, ck: false, wr: false, out: cx.out, ir: cx.ir, fb: cx.fb, ns: cx.ns, fr: cx.fr, call: cx.call, pd: cx.pd, q: nil_sp(), ly: cx.ly }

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

// `'(' NAME ')' '::' 'usize'` — the size pin the Floor spellings carry.
// The NAME must be a NUMBER const; its folded value is the pin's. The
// return couples the value and the after-position; err 1 is any other
// shape, err carried from the fold otherwise.
record Pin { err: Int, name: Span, value: Int, after: Int }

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

// The carve prologue — the first two lets of main under the input law:
//
//    let B = Floor::mmap((K)::usize);
//    let R = Region { offset: B, size: (K)::usize };
//
// One carve per program (the entry owns the one reservation —
// docs/floor.md), both size pins the SAME const name (one number, one
// declaration — Law 2), 1 <= k <= MAX_CARVE (err 15).
record Carve { err: Int, base: Span, reg: Span, kname: Span, k: Int, after: Int }

fn carve_err(e: Int) -> Carve = Carve { err: e, base: nil_sp(), reg: nil_sp(), kname: nil_sp(), k: 0, after: 0 }

// No carve at all — what a HELPER body's closing step carries, because a
// release statement stands in main's body and nowhere else.
fn no_carve() -> Carve = carve_err(0)

// Whether main's body opens with the carve spelling at all — the fork
// between the pure path and the input path.
fn has_carve(src: Region, len: Int, body: Int) -> Bool {
   let t = Lexer::next_token(src, len, body);
   if Lexer::kind_code(t.kind) != 128 { false }
   else {
      let nm = Lexer::next_token(src, len, t.span.end);
      if Lexer::kind_code(nm.kind) != 1 { false }
      else {
         let pe = Expect::kind(src, len, nm.span.end, 59);
         qual_at(src, len, pe, "Floor"::String, "mmap"::String) >= 0
      }
   }
}

fn carve_at(src: Region, len: Int, tb: Table, body: Int) -> Carve {
   let t0 = Expect::kind(src, len, body, 128);
   let b = Lexer::next_token(src, len, t0);
   let pe = Expect::kind(src, len, b.span.end, 59);
   let pm = qual_at(src, len, pe, "Floor"::String, "mmap"::String);
   let pl = Expect::kind(src, len, pm, 42);
   if pl < 0 { carve_err(1) }
   else {
      let k1 = usize_pin(src, len, tb, pl);
      if k1.err != 0 { carve_err(k1.err) }
      else {
         let pr = Expect::kind(src, len, k1.after, 43);
         let ps = Expect::kind(src, len, pr, 52);
         let t1 = Expect::kind(src, len, ps, 128);
         let r = Lexer::next_token(src, len, t1);
         let pe2 = Expect::kind(src, len, r.span.end, 59);
         let pg = Expect::word(src, len, pe2, "Region"::String);
         let pb = Expect::kind(src, len, pg, 40);
         let po = Expect::word(src, len, pb, "offset"::String);
         let pc = Expect::kind(src, len, po, 51);
         let bt = Lexer::next_token(src, len, pc);
         let pcm = Expect::kind(src, len, bt.span.end, 53);
         let pz = Expect::word(src, len, pcm, "size"::String);
         let pc2 = Expect::kind(src, len, pz, 51);
         if pc2 < 0 { carve_err(1) }
         else {
            let k2 = usize_pin(src, len, tb, pc2);
            if k2.err != 0 { carve_err(k2.err) }
            else {
               let pbr = Expect::kind(src, len, k2.after, 41);
               let ps2 = Expect::kind(src, len, pbr, 52);
               if ps2 < 0 { carve_err(1) }
               else if Lexer::kind_code(b.kind) != 1 { carve_err(1) }
               else if Lexer::kind_code(r.kind) != 1 { carve_err(1) }
               else if !Token::span_eq(src, bt.span.start, bt.span.end, b.span.start, b.span.end) { carve_err(1) }
               else if !Token::span_eq(src, k2.name.start, k2.name.end, k1.name.start, k1.name.end) { carve_err(1) }
               else if (k1.value < 1) || (k1.value > MAX_CARVE) { carve_err(15) }
               else { Carve { err: 0, base: b.span, reg: r.span, kname: k1.name, k: k1.value, after: ps2 } }
            }
         }
      }
   }
}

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

// ── declaration enumeration — the source region is the fn table too ───────

record FnAt { found: Bool, name: Span }

// The i-th fn declaration's name, in source order, by re-walking the
// declarations — main is one of them. rec<20>: the declaration envelope
// (Table::MAX_ROWS), the same pigeonhole as Recognize's
// own walks. The bound itself is a literal because `rec<N>` reads an
// integer token, never a const path.
fn nth_fn(src: Region, len: Int, sec: Int, i: Int) -> FnAt = nth_fn_from(src, len, sec, i, 0)

fn rec<20> nth_fn_from(src: Region, len: Int, pos: Int, i: Int, seen: Int) -> FnAt {
   if seen > 20 { FnAt { found: false, name: nil_sp() } }
   else {
      let d = Recognize::next_decl(src, len, pos);
      if d.kind == 0 { FnAt { found: false, name: nil_sp() } }
      else if (d.kind == 2) && (i == 0) { FnAt { found: true, name: d.name.span } }
      else if d.kind == 2 { nth_fn_from(src, len, d.after, i - 1, seen + 1) }
      else { nth_fn_from(src, len, d.after, i, seen + 1) }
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

fn is_main_fn(src: Region, sp: Span) -> Bool {
   let t = Token { kind: TokenKind::Ident, span: sp };
   Token::word_is(src, t, "main"::String)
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

fn text_of(ly: Lay) -> Int = (ly.tmain + Emit::EXIT_RAX_SIZE) + toff_sum(ly, Table::MAX_FNS, 0)

// ── the arguments of one call — values, intervals, temp seats ─────────────
// A runtime argument is evaluated and PARKED in a caller temp before the
// next argument runs, because an argument may itself contain a call to the
// SAME callee — writing param slots as we go would let the inner call
// overwrite the outer's arguments. Temps are dense: the i-th RUNTIME
// argument parks at temp d + i(runtime-only count), folded arguments park
// nowhere (a computed value occupies no memory — Law 1).

record GArg { err: Int, done: Bool, has: Bool, folded: Bool, value: Int, lo: Int, hi: Int, tidx: Int, after: Int, at: Int, tmax: Int, hit: Bool }

record GArgs {
   err: Int, n: Int,
   f0: Bool, x0: Int, lo0: Int, hi0: Int, t0: Int,
   f1: Bool, x1: Int, lo1: Int, hi1: Int, t1: Int,
   f2: Bool, x2: Int, lo2: Int, hi2: Int, t2: Int,
   f3: Bool, x3: Int, lo3: Int, hi3: Int, t3: Int,
   after: Int, at: Int, tmax: Int, hit: Bool, rt: Int,
}

fn no_gargs(at: Int) -> GArgs =
   GArgs {
      err: 0, n: 0,
      f0: false, x0: 0, lo0: 0, hi0: 0, t0: 0,
      f1: false, x1: 0, lo1: 0, hi1: 0, t1: 0,
      f2: false, x2: 0, lo2: 0, hi2: 0, t2: 0,
      f3: false, x3: 0, lo3: 0, hi3: 0, t3: 0,
      after: 0, at: at, tmax: 0, hit: false, rt: 0,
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
      GArgs { err: s.err, n: 0, f0: false, x0: 0, lo0: 0, hi0: 0, t0: 0, f1: false, x1: 0, lo1: 0, hi1: 0, t1: 0, f2: false, x2: 0, lo2: 0, hi2: 0, t2: 0, f3: false, x3: 0, lo3: 0, hi3: 0, t3: 0, after: 0, at: 0, tmax: 0, hit: false, rt: 0 }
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
         after: s.after, at: s.at, tmax: gmax(ac.tmax, s.tmax), hit: ac.hit || s.hit, rt: if s.has && !s.folded { ac.rt + 1 } else { ac.rt },
      }
   }
}

// ── the walk — one grammar, three modes ───────────────────────────────────
// The cycle {gen_expr_at, gen_mul_at, gen_atom_at, gen_if_at, gen_else_at,
// gen_cond_at, gen_cand_at, gen_cprim_at, gen_tatom_at, gen_call_at,
// gen_arg_at, gen_args_at, gen_read_at, gen_lets_at, gen_main_walk,
// measure_fn, is_emitted}. Its turn bound is Eval's own product — 9
// nesting levels × 9 chain links × 9 call levels = 729 turns on one path —
// DOUBLED once: under `wr` an if arm or a short-circuit tail launches one
// count sub-walk (which launches none), and compile's measure/reach
// helpers stand under the pipeline, not under a walk. 729 outer + 729
// nested = 1458 turns ⇒ rec<1457>, on this member alone (E0901/E0902).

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
         else { gfold(f.value, r.after, r.at, gmax(l.tmax, r.tmax), l.hit || r.hit) }
      }
      else {
         let at1 = e_rcx(cx, r.at);
         let at2 = e_imm(cx, at1, l.value);
         let at3 = e_op(cx, at2, op);
         let iv = if cx.ck { iv_of(op, l.value, l.value, r.lo, r.hi) } else { iv_ok(0, 0) };
         if iv.err != 0 { gerr(iv.err) }
         else { grun(iv.lo, iv.hi, r.after, at3, gmax(l.tmax, r.tmax), l.hit || r.hit) }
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
         else { grun(iv.lo, iv.hi, r.after, at4, gmax(gmax(l.tmax, r.tmax), d + 1), l.hit || r.hit) }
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
      if f.err != 0 { gerr(f.err) } else { gfold(f.value, f.after, at, 0, false) }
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
// is not a value"): kinds 2 and 3 refuse in every NUMBER position.
fn gen_name_at(src: Region, len: Int, cx: GCx, at: Int, t: Token) -> GOut {
   let i = gidx(src, cx.fr, t.span);
   if i >= 0 {
      let kd = gkind(cx.fr, i);
      if kd == 0 { gfold(gval(cx.fr, i), t.span.end, at, 0, false) }
      else if kd == 1 {
         let at1 = e_load(cx, at, slot_addr(cx, gval(cx.fr, i)));
         grun(glo(cx.fr, i), ghi(cx.fr, i), t.span.end, at1, 0, false)
      }
      else if kd == 4 { gen_field_load(src, len, cx, at, t, i) }
      else { gerr(1) }
   }
   else {
      let cr = Table::lookup(src, cx.tb, t.span);
      if cr.kind != 2 { gerr(1) }
      else if cr.code != 1 { gerr(1) }
      else {
         let v = Eval::eval_const_init(src, len, cr.at, cx.tb, cr.code);
         if v.err != 0 { gerr(v.err) } else { gfold(v.value, t.span.end, at, 0, false) }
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
                           grun(0 - 4095, ln.value, pe, at1, gmax(fd.tmax, ln.tmax), fd.hit || ln.hit)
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
         if v.err != 0 { gerr(v.err) } else { gfold(v.value, after, at, 0, false) }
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
                  grun(0, 255, p4, at1, ix.tmax, ix.hit)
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
         else { GOut { err: 0, folded: inner.folded, value: inner.value, lo: inner.lo, hi: inner.hi, after: pr, at: inner.at, tmax: inner.tmax, hit: inner.hit, rl: 0 } }
      }
   }
}

// ── the call ──────────────────────────────────────────────────────────────

// One argument slot, in the caller's context at temp depth d + rt.
fn gen_arg_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int, rt: Int, first: Bool) -> GArg {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) == 43 {
      if first { GArg { err: 0, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: t.span.end, at: at, tmax: 0, hit: false } }
      else { GArg { err: 1, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, hit: false } }
   }
   else {
      let v = gen_expr_at(src, len, pos, cx, at, d + rt);
      if v.err != 0 { GArg { err: v.err, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, hit: false } }
      else {
         let atp = if v.folded { v.at } else { e_store(cx, v.at, temp_addr(cx, d + rt)) };
         let tm = if v.folded { v.tmax } else { gmax(v.tmax, (d + rt) + 1) };
         let tn = Lexer::next_token(src, len, v.after);
         let kn = Lexer::kind_code(tn.kind);
         if kn == 53 { GArg { err: 0, done: false, has: true, folded: v.folded, value: v.value, lo: v.lo, hi: v.hi, tidx: d + rt, after: tn.span.end, at: atp, tmax: tm, hit: v.hit } }
         else if kn == 43 { GArg { err: 0, done: true, has: true, folded: v.folded, value: v.value, lo: v.lo, hi: v.hi, tidx: d + rt, after: tn.span.end, at: atp, tmax: tm, hit: v.hit } }
         else { GArg { err: 1, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, hit: false } }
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
            else { push_garg(a3, GArg { err: 1, done: true, has: false, folded: false, value: 0, lo: 0, hi: 0, tidx: 0, after: 0, at: 0, tmax: 0, hit: false }) }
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
// are proven per site, and the reach query rides the same walk.
fn gen_call_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int, fr: FnRef, name: Span) -> GOut {
   let ac = gen_args_at(src, len, pos, cx, at, d);
   if ac.err != 0 { gerr(ac.err) }
   else if ac.n != fr.ps.n { gerr(11) }
   else if cx.call >= Eval::MAX_CALL { gerr(10) }
   else if cx.ck && Eval::params_dup(src, cx.tb, fr.ps) { gerr(9) }
   else if ac.rt == 0 {
      let eo = Eval::eval_called_body(src, len, fr.body, cx.tb, folded_frame(fr.ps, ac), cx.call + 1);
      if eo.err != 0 { gerr(eo.err) }
      else { gfold(eo.value, ac.after, ac.at, ac.tmax, ac.hit) }
   }
   else {
      let hit0 = ac.hit || span_is(src, name, cx.q);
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
         grun(lo, hi, ac.after, at2, ac.tmax, hit0 || (cx.ck && ce.hit))
      }
   }
}

fn span_is(src: Region, a: Span, b: Span) -> Bool {
   if (b.start == 0) && (b.end == 0) { false }
   else { Token::span_eq(src, a.start, a.end, b.start, b.end) }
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
// bytes. A runtime condition emits both arms around jz/jmp whose spans are
// count sub-walks — no fixups, the sizes are re-derived (Law 1).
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
                  else { GOut { err: 0, folded: th.folded, value: th.value, lo: th.lo, hi: th.hi, after: dd, at: th.at, tmax: gmax(c.tmax, th.tmax), hit: c.hit || th.hit, rl: 0 } }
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
                  else { GOut { err: 0, folded: el.folded, value: el.value, lo: el.lo, hi: el.hi, after: el.after, at: el.at, tmax: gmax(c.tmax, el.tmax), hit: c.hit || el.hit, rl: 0 } }
               }
            }
         }
      }
      else {
         let at1 = e_test(cx, c.at);
         let tsz = if cx.wr {
            let tc = gen_expr_at(src, len, pb, gcount(cx), 0, d);
            (tc.at + (if tc.folded { Emit::IMM_SIZE } else { 0 })) + Emit::JMP_SIZE
         } else { 0 };
         let at2 = e_jz(cx, at1, tsz);
         let th = gen_expr_at(src, len, pb, ref_then_cx(cx, rf), at2, d);
         if th.err != 0 { th }
         else {
            let that = if th.folded { e_imm(cx, th.at, th.value) } else { th.at };
            let pc = Expect::kind(src, len, th.after, 41);
            let pl = Expect::kind(src, len, pc, 137);
            if pl < 0 { gerr(1) }
            else {
               let esz = if cx.wr {
                  let ec = gen_else_at(src, len, pl, gcount(cx), 0, d);
                  ec.at + (if ec.folded { Emit::IMM_SIZE } else { 0 })
               } else { 0 };
               let at3 = e_jmp(cx, that, esz);
               let el = gen_else_at(src, len, pl, ref_else_cx(cx, rf), at3, d);
               if el.err != 0 { el }
               else {
                  let elat = if el.folded { e_imm(cx, el.at, el.value) } else { el.at };
                  grun(gmin(th.lo, el.lo), gmax(th.hi, el.hi), el.after, elat,
                     gmax(c.tmax, gmax(th.tmax, el.tmax)), (c.hit || th.hit) || el.hit)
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
            else { GOut { err: 0, folded: r.folded, value: r.value, lo: r.lo, hi: r.hi, after: pc, at: r.at, tmax: r.tmax, hit: r.hit, rl: 0 } }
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
            if dd < 0 { gskip(dd) } else { gfold(1, dd, l.at, l.tmax, l.hit) }
         }
         else { gen_cand_at(src, len, t.span.end, cx, l.at, d) }
      }
      else {
         let at1 = e_test(cx, l.at);
         let rsz = if cx.wr {
            let rc = gen_cand_at(src, len, t.span.end, gcount(cx), 0, d);
            rc.at + (if rc.folded { Emit::IMM_SIZE } else { 0 })
         } else { 0 };
         let at2 = e_jnz(cx, at1, rsz);
         let r = gen_cand_at(src, len, t.span.end, cx, at2, d);
         if r.err != 0 { r }
         else {
            let rat = if r.folded { e_imm(cx, r.at, r.value) } else { r.at };
            grun(0, 1, r.after, rat, gmax(l.tmax, r.tmax), l.hit || r.hit)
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
            if dd < 0 { gskip(dd) } else { gfold(0, dd, l.at, l.tmax, l.hit) }
         }
         else { gen_cprim_at(src, len, t.span.end, cx, l.at, d) }
      }
      else {
         let at1 = e_test(cx, l.at);
         let rsz = if cx.wr {
            let rc = gen_cprim_at(src, len, t.span.end, gcount(cx), 0, d);
            rc.at + (if rc.folded { Emit::IMM_SIZE } else { 0 })
         } else { 0 };
         let at2 = e_jz(cx, at1, rsz);
         let r = gen_cprim_at(src, len, t.span.end, cx, at2, d);
         if r.err != 0 { r }
         else {
            let rat = if r.folded { e_imm(cx, r.at, r.value) } else { r.at };
            grun(0, 1, r.after, rat, gmax(l.tmax, r.tmax), l.hit || r.hit)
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
      else if r.folded { gfold(Eval::compare(code, l.value, r.value), r.after, r.at, gmax(l.tmax, r.tmax), l.hit || r.hit) }
      else {
         let at1 = e_rcx(cx, r.at);
         let at2 = e_imm(cx, at1, l.value);
         let at3 = e_cmp(cx, at2, code);
         grun(0, 1, r.after, at3, gmax(l.tmax, r.tmax), l.hit || r.hit)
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
         grun(0, 1, r.after, at4, gmax(gmax(l.tmax, r.tmax), d + 1), l.hit || r.hit)
      }
   }
}

fn gen_cprim_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int, d: Int) -> GOut {
   let t = Lexer::next_token(src, len, pos);
   if Eval::op_char(src, t) == 33 {
      let v = gen_tatom_at(src, len, t.span.end, cx, at, d);
      if v.err != 0 { v }
      else if v.folded { gfold(1 - v.value, v.after, v.at, v.tmax, v.hit) }
      else {
         let at1 = e_not(cx, v.at);
         grun(0, 1, v.after, at1, v.tmax, v.hit)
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
   if k == 140 { gfold(1, t.span.end, at, 0, false) }
   else if k == 141 { gfold(0, t.span.end, at, 0, false) }
   else if k == 1 {
      let eo = Eval::eval_truth(src, len, pos, cx.tb);
      if eo.err != 0 { gerr(eo.err) } else { gfold(eo.value, eo.after, at, 0, false) }
   }
   else if k != 42 { gerr(1) }
   else if cx.pd >= Eval::MAX_PD { gerr(8) }
   else {
      let inner = gen_cond_at(src, len, t.span.end, gdeeper(cx), at, d);
      if inner.err != 0 { inner }
      else {
         let pr = Expect::kind(src, len, inner.after, 43);
         if pr < 0 { gerr(1) }
         else { GOut { err: 0, folded: inner.folded, value: inner.value, lo: inner.lo, hi: inner.hi, after: pr, at: inner.at, tmax: inner.tmax, hit: inner.hit, rl: 0 } }
      }
   }
}

// ── bodies — lets bind, the tail lands in rax ─────────────────────────────

fn gdup(src: Region, cx: GCx, sp: Span) -> Bool =
   (gidx(src, cx.fr, sp) >= 0) || Table::has(src, cx.tb, sp)

record LetStep { err: Int, is_let: Bool, pos: Int, at: Int, tmax: Int, hit: Bool, fr: GSlots }

fn let_err(e: Int, fr: GSlots) -> LetStep =
   LetStep { err: e, is_let: false, pos: 0, at: 0, tmax: 0, hit: false, fr: fr }

// One `let NAME = expr;` — a folded value binds without memory, a runtime
// value takes the next slot and is stored (over-written, never freed).
fn gen_let_step(src: Region, len: Int, pos: Int, cx: GCx, at: Int, nl: Int) -> LetStep {
   let t = Lexer::next_token(src, len, pos);
   if Lexer::kind_code(t.kind) != 128 { LetStep { err: 0, is_let: false, pos: pos, at: at, tmax: 0, hit: false, fr: cx.fr } }
   else if nl >= Eval::MAX_LETS { let_err(14, cx.fr) }
   else if Lexer::kind_code(Lexer::next_token(src, len, t.span.end).kind) == 129 {
      gen_let_mut(src, len, Lexer::next_token(src, len, t.span.end).span.end, cx, at)
   }
   else {
      let nm = Lexer::next_token(src, len, t.span.end);
      if Lexer::kind_code(nm.kind) != 1 { let_err(1, cx.fr) }
      else {
         let pe = Expect::kind(src, len, nm.span.end, 59);
         if pe < 0 { let_err(1, cx.fr) }
         else {
            let v = gen_expr_at(src, len, pe, cx, at, 0);
            if v.err != 0 { let_err(v.err, cx.fr) }
            else {
               let ps = Expect::kind(src, len, v.after, 52);
               if ps < 0 { let_err(1, cx.fr) }
               else if gdup(src, cx, nm.span) { let_err(9, cx.fr) }
               else if v.folded {
                  LetStep { err: 0, is_let: true, pos: ps, at: v.at, tmax: v.tmax, hit: v.hit, fr: gbind(cx.fr, nm.span, 0, v.value, 0 - 1, v.value, v.value) }
               }
               else {
                  let idx = grt(cx.tb, cx.fr);
                  let at2 = e_store(cx, v.at, slot_addr(cx, idx));
                  LetStep { err: 0, is_let: true, pos: ps, at: at2, tmax: v.tmax, hit: v.hit, fr: gbind(cx.fr, nm.span, 1, idx, 0 - 1, v.lo, v.hi) }
               }
            }
         }
      }
   }
}

// `let mut NAME ':' T '=' T { … } ';'` — the bootstrap's own mutable-local
// spelling, from just after the `mut`. The local takes `words(T)` words of
// the plex at the next free word; the literal is judged by the fold's ONE
// law and then laid at the table's own offsets; and the binding carries the
// ROW, never a copy of the fields. The type is MANIFEST because the size is
// read off a declared row — a size is never inferred from a value (Law 1).
fn gen_let_mut(src: Region, len: Int, pos: Int, cx: GCx, at: Int) -> LetStep {
   let nm = Lexer::next_token(src, len, pos);
   let pc = Expect::kind(src, len, nm.span.end, 51);
   if Lexer::kind_code(nm.kind) != 1 { let_err(1, cx.fr) }
   else if pc < 0 { let_err(1, cx.fr) }
   else {
      let ty = Lexer::next_token(src, len, pc);
      let row = Table::index_of(src, cx.tb, ty.span);
      let e = Table::row_of(cx.tb, row);
      if row < 0 { let_err(1, cx.fr) }
      else if e.kind != 4 { let_err(1, cx.fr) }
      else if rec_words(e.size) < 0 { let_err(1, cx.fr) }
      else {
         let pe = Expect::kind(src, len, ty.span.end, 59);
         if pe < 0 { let_err(1, cx.fr) }
         else if Eval::lit_row_at(src, len, cx.tb, pe) != row { let_err(1, cx.fr) }
         else {
            let pb = Expect::kind(src, len, Lexer::next_token(src, len, pe).span.end, 40);
            let chk = Eval::fold_lit_at(src, len, cx.tb, e, pb);
            if pb < 0 { let_err(1, cx.fr) }
            else if chk.err != 0 { let_err(chk.err, cx.fr) }
            else {
               let ps = Expect::kind(src, len, chk.after, 52);
               if ps < 0 { let_err(1, cx.fr) }
               else if gdup(src, cx, nm.span) { let_err(9, cx.fr) }
               else {
                  let base = grt(cx.tb, cx.fr);
                  let ly = gen_lit_at(src, len, cx, at, e, pb, base);
                  if ly.err != 0 { let_err(ly.err, cx.fr) }
                  else {
                     LetStep { err: 0, is_let: true, pos: ps, at: ly.at, tmax: 0, hit: false,
                        fr: gbind(cx.fr, nm.span, 4, base, row, ly.lo, ly.hi) }
                  }
               }
            }
         }
      }
   }
}

// ── the store statements — `PATH with mut <expr>;` between lets and tail ──
// A store has no value: it is a STATEMENT, and what it hands on is the frame
// whose local now also carries the stored value's interval.

record Stores { err: Int, pos: Int, at: Int, tmax: Int, hit: Bool, fr: GSlots }

fn store_err(e: Int, fr: GSlots) -> Stores =
   Stores { err: e, pos: 0, at: 0, tmax: 0, hit: false, fr: fr }

// ONE store: the path resolves against the table and the value lands at THAT
// word — the same address a load of the same path reads, spelled once
// (`gpath_at`). The local's interval JOINS the stored value's, which is what
// makes every later load of any of its words sound.
fn gen_store_at(src: Region, len: Int, pos: Int, cx: GCx, at: Int) -> Stores {
   let hd = Lexer::next_token(src, len, pos);
   let i = gidx(src, cx.fr, hd.span);
   if i < 0 { store_err(1, cx.fr) }
   else if gkind(cx.fr, i) != 4 { store_err(1, cx.fr) }
   else {
      let p = gpath_at(src, len, hd.span.end, cx, grow(cx.fr, i), gval(cx.fr, i), 0);
      if p.err != 0 { store_err(p.err, cx.fr) }
      else {
         let pm = Expect::kind(src, len, Expect::kind(src, len, p.after, 142), 129);
         if pm < 0 { store_err(1, cx.fr) }
         else {
            let v = gen_expr_at(src, len, pm, cx, at, 0);
            if v.err != 0 { store_err(v.err, cx.fr) }
            else {
               let ps = Expect::kind(src, len, v.after, 52);
               if ps < 0 { store_err(1, cx.fr) }
               else {
                  let a1 = if v.folded { e_imm(cx, v.at, v.value) } else { v.at };
                  let a2 = e_store(cx, a1, slot_addr(cx, p.word));
                  Stores { err: 0, pos: ps, at: a2, tmax: v.tmax, hit: v.hit,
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
      Stores { err: 0, pos: pos, at: at, tmax: 0, hit: false, fr: cx.fr }
   }
   else if ns >= Eval::MAX_STORES { store_err(18, cx.fr) }
   else {
      let s = gen_store_at(src, len, pos, cx, at);
      if s.err != 0 { s }
      else {
         let r = gen_stores_at(src, len, s.pos, gwith(cx, s.fr), s.at, ns + 1);
         if r.err != 0 { r }
         else { Stores { err: 0, pos: r.pos, at: r.at, tmax: gmax(s.tmax, r.tmax), hit: s.hit || r.hit, fr: r.fr } }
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
               at: r.at, tmax: gmax(st.tmax, r.tmax), hit: st.hit || r.hit, rl: r.rl }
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
      GOut { err: 0, folded: e.folded, value: e.value, lo: e.lo, hi: e.hi, after: e.after, at: eat, tmax: e.tmax, hit: e.hit, rl: grt(cx.tb, cx.fr) }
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
      else { GOut { err: 0, folded: r.folded, value: r.value, lo: r.lo, hi: r.hi, after: r.after, at: r.at, tmax: gmax(s.tmax, r.tmax), hit: s.hit || r.hit, rl: r.rl } }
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
      else { GOut { err: 0, folded: r.folded, value: r.value, lo: r.lo, hi: r.hi, after: r.after, at: r.at, tmax: gmax(s.tmax, r.tmax), hit: s.hit || r.hit, rl: r.rl } }
   }
   else { gen_stores_tail(src, len, pos, cx, at, true, cv) }
}

// Main's whole body: the carve re-parsed (never remembered), its two
// bindings, then the lets. The carve lets ARE two of the four (the let
// envelope counts every let, Recognize's own walk included).
fn gen_main_walk(src: Region, len: Int, cx: GCx, body: Int) -> GOut {
   let cv = carve_at(src, len, cx.tb, body);
   if cv.err != 0 { gerr(cv.err) }
   else {
      let fr0 = gbind(gbind(gempty(), cv.base, 2, 0, 0 - 1, 0, 0), cv.reg, 3, cv.k, 0 - 1, 0, 0);
      gen_main_lets(src, len, cv.after, gwith(cx, fr0), 0, 2, cv)
   }
}

// ── the pipeline — check, measure, write, seal ────────────────────────────

fn params_frame(ps: Params) -> GSlots {
   let f0 = gempty();
   let f1 = if ps.n > 0 { gbind(f0, Eval::param_span(ps, 0), 1, 0, 0 - 1, 0, 0) } else { f0 };
   let f2 = if ps.n > 1 { gbind(f1, Eval::param_span(ps, 1), 1, 1, 0 - 1, 0, 0) } else { f1 };
   let f3 = if ps.n > 2 { gbind(f2, Eval::param_span(ps, 2), 1, 2, 0 - 1, 0, 0) } else { f2 };
   if ps.n > 3 { gbind(f3, Eval::param_span(ps, 3), 1, 3, 0 - 1, 0, 0) } else { f3 }
}

fn gcx_of(sec: Int, tb: Table, k: Int, ck: Bool, wr: Bool, out: Region, ir: Region, fb: Int, ns: Int, fr: GSlots, q: Span, ly: Lay) -> GCx =
   GCx { sec: sec, tb: tb, k: k, ck: ck, wr: wr, out: out, ir: ir, fb: fb, ns: ns, fr: fr, call: 0, pd: 0, q: q, ly: ly }

record Meas { err: Int, ts: Int, ns: Int, w: Int }

// One helper fn's measure: text size, slot count, frame words — the count
// walk of its body under a params-only frame.
fn measure_fn(src: Region, len: Int, sec: Int, tb: Table, k: Int, out: Region, ir: Region, name: Span) -> Meas {
   let fr = Eval::fn_ref(src, len, tb, name);
   if fr.bad || !fr.found { Meas { err: 1, ts: 0, ns: 0, w: 0 } }
   else {
      let cx = gcx_of(sec, tb, k, false, false, out, ir, 0, 0, params_frame(fr.ps), nil_sp(), lay_zero());
      let g = gen_lets_at(src, len, fr.body, cx, 0, 0);
      if g.err != 0 { Meas { err: g.err, ts: 0, ns: 0, w: 0 } }
      else { Meas { err: 0, ts: g.at, ns: g.rl, w: g.rl + g.tmax } }
   }
}

// Whether fn `name` is reached by a runtime call from main — the check
// walk with the reach query; transitive because the check walk enters
// every emitted callee body it meets.
fn is_emitted(src: Region, len: Int, sec: Int, tb: Table, body: Int, k: Int, out: Region, ir: Region, name: Span) -> Bool {
   let cx = gcx_of(sec, tb, k, true, false, out, ir, 0, 0, gempty(), name, lay_zero());
   gen_main_walk(src, len, cx, body).hit
}

fn lay_row(src: Region, len: Int, sec: Int, tb: Table, body: Int, k: Int, out: Region, ir: Region, i: Int) -> LayFn {
   let f = nth_fn(src, len, sec, i);
   if !f.found { LayFn { em: false, w: 0, ns: 0, ts: 0 } }
   else if is_main_fn(src, f.name) { LayFn { em: false, w: 0, ns: 0, ts: 0 } }
   else if !is_emitted(src, len, sec, tb, body, k, out, ir, f.name) { LayFn { em: false, w: 0, ns: 0, ts: 0 } }
   else {
      let m = measure_fn(src, len, sec, tb, k, out, ir, f.name);
      LayFn { em: true, w: m.w, ns: m.ns, ts: m.ts }
   }
}

fn build_lay(src: Region, len: Int, sec: Int, tb: Table, body: Int, k: Int, out: Region, ir: Region) -> Lay {
   let cm = gcx_of(sec, tb, k, false, false, out, ir, 0, 0, gempty(), nil_sp(), lay_zero());
   let gm = gen_main_walk(src, len, cm, body);
   let r0 = lay_row(src, len, sec, tb, body, k, out, ir, 0);
   let r1 = lay_row(src, len, sec, tb, body, k, out, ir, 1);
   let r2 = lay_row(src, len, sec, tb, body, k, out, ir, 2);
   let r3 = lay_row(src, len, sec, tb, body, k, out, ir, 3);
   let r4 = lay_row(src, len, sec, tb, body, k, out, ir, 4);
   let r5 = lay_row(src, len, sec, tb, body, k, out, ir, 5);
   let r6 = lay_row(src, len, sec, tb, body, k, out, ir, 6);
   let r7 = lay_row(src, len, sec, tb, body, k, out, ir, 7);
   Lay {
      tmain: gm.at, wmain: gm.rl + gm.tmax, nsm: gm.rl,
      e0: r0.em, w0: r0.w, n0: r0.ns, t0: r0.ts,
      e1: r1.em, w1: r1.w, n1: r1.ns, t1: r1.ts,
      e2: r2.em, w2: r2.w, n2: r2.ns, t2: r2.ts,
      e3: r3.em, w3: r3.w, n3: r3.ns, t3: r3.ts,
      e4: r4.em, w4: r4.w, n4: r4.ns, t4: r4.ts,
      e5: r5.em, w5: r5.w, n5: r5.ns, t5: r5.ts,
      e6: r6.em, w6: r6.w, n6: r6.ns, t6: r6.ts,
      e7: r7.em, w7: r7.w, n7: r7.ns, t7: r7.ts,
   }
}

// Every emitted fn's body, in declaration order, ret-terminated. rec<8>:
// the fn envelope, Table::MAX_FNS — a literal only because `rec<N>` reads
// an integer token.
fn rec<8> write_fns(src: Region, len: Int, sec: Int, tb: Table, k: Int, out: Region, ir: Region, ly: Lay, i: Int, at: Int) -> Int {
   if i >= Table::MAX_FNS { at }
   else {
      let f = nth_fn(src, len, sec, i);
      if !f.found { at }
      else if !lay_em(ly, i) { write_fns(src, len, sec, tb, k, out, ir, ly, i + 1, at) }
      else {
         let fr = Eval::fn_ref(src, len, tb, f.name);
         let cx = gcx_of(sec, tb, k, false, true, out, ir, fb_of(ly, k, i), lay_ns(ly, i), params_frame(fr.ps), nil_sp(), ly);
         let g = gen_lets_at(src, len, fr.body, cx, at, 0);
         let at2 = e_ret(cx, g.at);
         write_fns(src, len, sec, tb, k, out, ir, ly, i + 1, at2)
      }
   }
}

fn gen_err(e: Int) -> GenRes = GenRes { err: e, size: 0 }

// The exit law over the check verdict: a folded tail is the old exact law;
// a runtime tail's whole interval must sit inside the exit's 0..=255 —
// proven, or refused as 2, never masked (Law 4).
fn exit_ok(g: GOut) -> Bool {
   if g.folded { (g.value >= 0) && (g.value <= 255) }
   else { (g.lo >= 0) && (g.hi <= 255) }
}

fn compile(src: Region, len: Int, elf: Region, ir: Region) -> GenRes {
   let p = Recognize::prepare(src, len);
   if p.err != 0 { gen_err(p.err) }
   else if !has_carve(src, len, p.body) {
      let o = Recognize::recognize(src, len);
      if !o.ok { gen_err(o.err) }
      else { GenRes { err: 0, size: Elf::emit_exit_elf(elf, o.value) } }
   }
   else {
      let cv = carve_at(src, len, p.tb, p.body);
      if cv.err != 0 { gen_err(cv.err) }
      else {
         let ckx = gcx_of(p.sec, p.tb, cv.k, true, false, elf, ir, 0, 0, gempty(), nil_sp(), lay_zero());
         let g = gen_main_walk(src, len, ckx, p.body);
         if g.err != 0 { gen_err(g.err) }
         else if !exit_ok(g) { gen_err(2) }
         else {
            let ly = build_lay(src, len, p.sec, p.tb, p.body, cv.k, elf, ir);
            // The write phase states the program as ROWS, then lays it as
            // bytes ONCE (plan.md §6). The stream is born empty here — one
            // birth per compile, so a second compile into a second region
            // stands on the same stream and states the same totals.
            Ir::reset(ir);
            let wx = gcx_of(p.sec, p.tb, cv.k, false, true, elf, ir, cv.k, ly.nsm, gempty(), nil_sp(), ly);
            let w = gen_main_walk(src, len, wx, p.body);
            let at1 = e_exit(wx, w.at);
            let text = write_fns(src, len, p.sec, p.tb, cv.k, elf, ir, ly, 0, at1);
            // The ONE decision-free walk: the rows in the order the walk
            // appended them, from the image's text field, and nothing else
            // in this compiler writes a text byte. Its end is the text the
            // layout declared — `text_pins_the_stream_totals` holds the two
            // against each other, both directions (Law 4).
            Ir::flush(ir, elf, Elf::TEXT_OFF2);
            let sealed = Elf::emit_input_headers(elf, text, plex_of(ly, cv.k));
            GenRes { err: 0, size: sealed + text }
         }
      }
   }
}

// ── tests — the machine's word (Law 3) ────────────────────────────────────
// Each test carves its ELF scratch from ONE reservation and releases it —
// the Elf.ck discipline at the code generator's scale. A program is a String
// literal read exactly as the driver reads a file: through the two rep words
// Recognize::recognize_str reads.

// One image's field. ELF_MAX is 983239 bytes (Elf::TEXT_OFF2 176 +
// TEXT_MAX 983063 = 15·65536 + 15 + 8·1);
// this is the round envelope over it, so `compile` never writes past a
// test's carve, whatever the program.
const ELF_SCRATCH: usize = 2097152;

// Two fields from ONE reservation — what the count/write agreement needs:
// the same program compiled into two disjoint regions.
const ELF_PAIR: usize = 4194304;

// The instruction stream's field, READ OFF Ir's own envelope rather than
// respelled (Law 2). A cell carves it behind the image field(s) from the
// SAME reservation the image came from, exactly as the driver's plex carves
// it behind the ELF field. One stream serves two compilations: `compile` is
// its one birth, so the second run stands on the stream the first one left
// and states its own totals over it.
// It is an `Int` cast at each carve — the two fields beside it are `usize`
// literals, and the bootstrap folds `(K)::usize` at a use position but not
// in a `const … : usize =` initializer (probed 2026-08-16, E0760: the test
// body does not lower). The cast idiom is the driver's own (Main.ck).
const IR_FIELD: Int = Ir::IR_MAX;

fn gsrc(s: String<512>) -> Region = Region { offset: s.value.position, size: s.value.len }

fn compile_str(s: String<512>, elf: Region, ir: Region) -> GenRes = compile(gsrc(s), s.value.len::Int, elf, ir)

// The carve alone, past the pipeline that hands it a decl section and a body.
fn carve_str(s: String<512>) -> Carve {
   let r = gsrc(s);
   let n = s.value.len::Int;
   let p = Recognize::prepare(r, n);
   carve_at(r, n, p.tb, p.body)
}

// The image's own little-endian reading — a test reads the field the kernel
// reads, never the number the emitter was handed.
fn u32_at(r: Region, at: Int) -> Int =
   (Bytes::at(r, at)::Int + (256 * Bytes::at(r, at + 1)::Int))
      + ((65536 * Bytes::at(r, at + 2)::Int) + (16777216 * Bytes::at(r, at + 3)::Int))

fn u64_at(r: Region, at: Int) -> Int = u32_at(r, at) + (4294967296 * u32_at(r, at + 4))

// The two compilations of one program, and the byte just past the declared
// size: a sentinel that survives proves nothing was written the size did not
// declare (Law 4, the over-cover direction).
record Agree { e1: Int, e2: Int, s1: Int, s2: Int, same: Bool, sealed: Bool }

fn compile_twice(s: String<512>, a: Region, b: Region, ir: Region) -> Agree {
   let g1 = compile_str(s, a, ir);
   Bytes::put(b, g1.size, 171::u8);          // 0xab, past what the first run declared
   let g2 = compile_str(s, b, ir);
   Agree {
      e1: g1.err, e2: g2.err, s1: g1.size, s2: g2.size,
      same: Bytes::byte_eq(a, b, g1.size),
      sealed: Bytes::at(b, g1.size) == 171::u8,
   }
}

test fn the_pure_path_is_still_the_fixed_exit_record() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nfn main() -> Int { 42 }"::String<512>, r, ir);
   Assert::check(g.err == 0, "the degenerate resident compiles");
   Assert::check(g.size == 132, "the folded image is exactly 132 bytes");
   Assert::check(g.size == Elf::FILE_SIZE, "132 is the emitter's own constant");
   Assert::check(Bytes::at(r, 0) == 127::u8, "magic byte 0 is 0x7f");
   Assert::check(Bytes::at(r, 1) == 69::u8, "magic byte 1 is E");
   Assert::check(Bytes::at(r, 2) == 76::u8, "magic byte 2 is L");
   Assert::check(Bytes::at(r, 3) == 70::u8, "magic byte 3 is F");
   Assert::check((u32_at(r, 56) % 65536) == 1, "e_phnum is 1 — no plex to reserve");
   Assert::check(u64_at(r, 24) == 4194424, "the entry is 0x400078, the folded image's");
   Assert::check(Bytes::at(r, 120) == 191::u8, "text opens with mov edi");
   Assert::check(Bytes::at(r, 121) == 42::u8, "the 42 stands at byte 121");
   Assert::check(Bytes::at(r, 130) == 15::u8, "text closes with syscall 0f");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_carve_parses_and_its_own_laws_refuse() -> Unit {
   let ok = carve_str("mod Main\nconst K: Int = 8;\nfn scale(x: Int) -> Int { x * 2 + 1 }\nfn main() -> Int {\nlet base = Floor::mmap((K)::usize);\nlet buf = Region { offset: base, size: (K)::usize };\nlet n = Floor::read_bytes(0, buf, K);\nlet b = (Bytes::at(buf, 0))::Int;\nFloor::munmap(base, (K)::usize);\nif n < 1 { 255 } else { scale(b % 20) }\n}\n"::String<512>);
   Assert::check(ok.err == 0, "the smoke program's carve parses");
   Assert::check(ok.k == 8, "the carve reserves the const's eight bytes");
   let two = carve_str("mod Main\nconst K: Int = 8;\nconst J: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (J)::usize };\n1\n}\n"::String<512>);
   Assert::check(two.err == 1, "two names for one number is not the carve");
   let zero = carve_str("mod Main\nconst K: Int = 0;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (K)::usize };\n1\n}\n"::String<512>);
   Assert::check(zero.err == 15, "a carve of nothing is outside the envelope");
   let past = carve_str("mod Main\nconst K: Int = 65537;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (K)::usize };\n1\n}\n"::String<512>);
   Assert::check(past.err == 15, "a carve past MAX_CARVE is refused, not clamped");
   Assert::check(MAX_CARVE == 65536, "the envelope has one declaration");
}

test fn a_folded_tail_still_walks_the_input_path() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let inp = Region { offset: base, size: ELF_SCRATCH };
   let pure = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet r = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, r, K);\n7\n}\n"::String<512>, inp, ir);
   Assert::check(g.err == 0, "a read with a folded tail compiles");
   Assert::check((u32_at(inp, 56) % 65536) == 2, "the input image carries two segments");
   // read (42) + n's slot store (8) + the folded tail's immediate (10) = 60,
   // then the exit epilogue (15): a text of 75 past the 176 header bytes.
   Assert::check(g.size == 251, "the read is emitted and the tail is one immediate");
   Assert::check(g.size == (Elf::TEXT_OFF2 + 75), "the text is what the walk counted");
   Assert::check(u64_at(inp, 160) == 16, "the plex is the carve plus n's one slot");
   let p = compile_str("mod Main\nfn main() -> Int { 7 }"::String<512>, pure, ir);
   Assert::check(p.err == 0, "the same number without a carve still folds");
   Assert::check(p.size == 132, "a pure program keeps the fixed record");
   Assert::check((u32_at(pure, 56) % 65536) == 1, "a pure program gains no segment");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

test fn the_exit_law_reads_the_interval_a_branch_refines() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let raw = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nn\n}\n"::String<512>, r, ir);
   Assert::check(raw.err == 2, "the kernel's -4095..len does not fit the exit");
   let guarded = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nif n < 1 { 0 } else { n }\n}\n"::String<512>, r, ir);
   Assert::check(guarded.err == 0, "the refinement makes the exit provable");
   Assert::check((u32_at(r, 56) % 65536) == 2, "the guarded program is an input image");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_value_laws_refuse_what_the_intervals_cannot_prove() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let div = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet b = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { 8 / (b - 1) }\n}\n"::String<512>, r, ir);
   Assert::check(div.err == 4, "a divisor whose interval spans zero is refused");
   let idx = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet b = (Bytes::at(q, 8))::Int;\nif n < 1 { 0 } else { b % 7 }\n}\n"::String<512>, r, ir);
   Assert::check(idx.err == 15, "a byte index past the carve leaves its envelope");
   let ln = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, 9);\nif n < 1 { 0 } else { 1 }\n}\n"::String<512>, r, ir);
   Assert::check(ln.err == 15, "a read longer than the carve leaves its envelope");
   let fd = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet a = Floor::mmap((K)::usize);\nlet q = Region { offset: a, size: (K)::usize };\nlet n = Floor::read_bytes(1, q, K);\nif n < 1 { 0 } else { 1 }\n}\n"::String<512>, r, ir);
   Assert::check(fd.err == 1, "stdin is the one readable fd of the emitted world");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn count_and_write_agree_byte_for_byte() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let chain = compile_twice("mod Main\nconst K: Int = 8;\nfn g(x: Int) -> Int { x + 1 }\nfn f(x: Int) -> Int { g(x) * 2 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { f(c % 9) }\n}\n"::String<512>, a, b, ir);
   Assert::check(chain.e1 == 0, "the call chain compiles");
   Assert::check(chain.e2 == 0, "the call chain compiles the second time");
   Assert::check(chain.s1 == chain.s2, "the call chain declares one size");
   Assert::check(chain.same, "the call chain's image is byte-identical");
   Assert::check(chain.sealed, "no byte reaches past the call chain's size");
   let branch = compile_twice("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 9 } else if c < 5 { 1 } else { 2 }\n}\n"::String<512>, a, b, ir);
   Assert::check(branch.e1 == 0, "the runtime choice compiles");
   Assert::check(branch.s1 == branch.s2, "the runtime choice declares one size");
   Assert::check(branch.same, "the runtime choice's image is byte-identical");
   Assert::check(branch.sealed, "no byte reaches past the runtime choice's size");
   let shortc = compile_twice("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif (n > 0) && (c < 200) { 3 } else { 4 }\n}\n"::String<512>, a, b, ir);
   Assert::check(shortc.e1 == 0, "the short circuit compiles");
   Assert::check(shortc.s1 == shortc.s2, "the short circuit declares one size");
   Assert::check(shortc.same, "the short circuit's image is byte-identical");
   Assert::check(shortc.sealed, "no byte reaches past the short circuit's size");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

// The seam's own law (plan.md §5, §6): the stream states the text size —
// Σ `size_of` over the rows the write walk appended — and that number IS the
// number the layout declared and the number the byte walk ends at. Three
// spellings of one length, held against each other in both directions, over
// a program carrying every shape the seam has to survive: an emitted fn, a
// runtime branch, a short circuit, and the read the input path exists for.
test fn the_stream_totals_are_the_declared_text() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nconst K: Int = 8;\nfn f(x: Int) -> Int { x + 1 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif (n > 0) && (c < 200) { f(c % 9) } else { 0 }\n}\n"::String<512>, a, ir);
   Assert::check(g.err == 0, "the fn, the branch, the short circuit and the read compile as one program");
   let t = Ir::totals(ir);
   Assert::check(t.n > 0, "the write walk stood rows in the stream");
   Assert::check(t.steps > 0, "and the same rows carry the program's STEP cost (Law 6)");
   // The layout's declared text is exactly what stands behind the headers:
   // `compile` returns TEXT_OFF2 + text, so the image states the layout's
   // number and the stream states the same one.
   Assert::check(t.text == (g.size - Elf::TEXT_OFF2), "the stream's text is the layout's text");
   Assert::check((Elf::TEXT_OFF2 + t.text) == g.size, "and the image is that text behind the headers — the other direction");
   // The byte walk's own end: the same rows laid again, into a second field,
   // finish exactly where the total said they would before a byte moved.
   let end = Ir::flush(ir, b, Elf::TEXT_OFF2);
   Assert::check(end == (Elf::TEXT_OFF2 + t.text), "flush ends where the stream declared it would");
   Assert::check(end == g.size, "which is the image's own size — three spellings, one length");
   // And re-laying is re-laying: the second walk over the same rows put the
   // same bytes down, so the pipeline's single flush is the whole image's
   // text and nothing else wrote one (Law 3).
   Assert::check(Bytes::at(b, Elf::TEXT_OFF2) == Bytes::at(a, Elf::TEXT_OFF2), "the text opens with the byte it opened with");
   Assert::check(Bytes::at(b, g.size - 1) == Bytes::at(a, g.size - 1), "and closes with the byte it closed with");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

test fn the_plex_is_the_carve_and_every_emitted_frame() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let g = compile_str("mod Main\nconst K: Int = 8;\nfn scale(x: Int) -> Int { x * 2 + 1 }\nfn main() -> Int {\nlet base = Floor::mmap((K)::usize);\nlet buf = Region { offset: base, size: (K)::usize };\nlet n = Floor::read_bytes(0, buf, K);\nlet b = (Bytes::at(buf, 0))::Int;\nFloor::munmap(base, (K)::usize);\nif n < 1 { 255 } else { scale(b % 20) }\n}\n"::String<512>, r, ir);
   Assert::check(g.err == 0, "the smoke program compiles");
   // The derivation, by the walk's own rules (Gen.ckh: words = params +
   // rlets + temps). main: `base` and `buf` are the carve's address and its
   // region — kinds 2 and 3, no memory; `n` and `b` are runtime lets, 2
   // slots. Its temps: `n < 1` parks the left operand in temp 0 while the
   // folded 1 runs, and `b % 20` parks `b` in temp 0 — high-water 1. So
   // words(main) = 0 + 2 + 1 = 3. scale: one param `x`, 1 slot; `x * 2`
   // parks x in temp 0 and `(x * 2) + 1` parks the product in temp 0 —
   // high-water 1. So words(scale) = 1 + 0 + 1 = 2. Two frames, one carve:
   //    plex = 8 + 8*(3 + 2) = 48.
   Assert::check(u64_at(r, 160) == 48, "the plex is the carve plus five words");
   Assert::check(u64_at(r, 160) == (8 + (8 * 5)), "48 is the sigma law, spelled");
   Assert::check(u64_at(r, 136) == Elf::DATA_VADDR, "the plex loads where the code addresses");
   Assert::check(u64_at(r, 152) == 0, "the plex carries no file bytes");
   Assert::check(u64_at(r, 96) == g.size, "p_filesz is the size compile returned");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_densest_text_stays_inside_the_envelope() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let five = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { ((((c%9)%8)%7)%6)%5 }\n}\n"::String<512>;
   let six = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { (((((c%9)%8)%7)%6)%5)%4 }\n}\n"::String<512>;
   // The same chain plus the two links Gen.ckh's envelope names, each two
   // source bytes long and each over a RUNTIME leaf: the add `+n`, then the
   // remainder `%n` on top of it. `n` is the read's own count, which the
   // guard `n < 1` refines to 1..8 in this arm — a divisor proven non-zero
   // at compile time, never checked at run time.
   let plus = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { ((((c%9)%8)%7)%6)%5+n }\n}\n"::String<512>;
   let rem = "mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { ((((c%9)%8)%7)%6)%5+n%n }\n}\n"::String<512>;
   let g5 = compile_str(five, a, ir);
   let g6 = compile_str(six, b, ir);
   Assert::check(g5.err == 0, "the dense chain compiles");
   Assert::check(g6.err == 0, "one link denser still compiles");
   let n5 = five.value.len::Int;
   let n6 = six.value.len::Int;
   Assert::check((g5.size - Elf::TEXT_OFF2) <= (C_TEXT * n5), "the text obeys C_TEXT over the whole source");
   Assert::check((g6.size - Elf::TEXT_OFF2) <= (C_TEXT * n6), "the denser text obeys it too");
   Assert::check(g5.size <= ELF_MAX, "the image sits inside the compiler's own field");
   // One more parenthesised remainder link over a FOLDED right operand:
   // park + immediate + unpark + the remainder, exactly — declared == actual
   // in both directions, so a cheaper OR a costlier encoder turns this red.
   Assert::check((g6.size - g5.size) == (((Emit::ABS_SIZE + Emit::IMM_SIZE) + Emit::ABS_SIZE) + Emit::DIV_REM_SIZE), "one folded link is park + immediate + unpark + remainder");
   let gp = compile_str(plus, a, ir);
   let gr = compile_str(rem, b, ir);
   Assert::check(gp.err == 0, "the add link over a runtime leaf compiles");
   Assert::check(gr.err == 0, "the remainder link over a runtime leaf compiles");
   let np = plus.value.len::Int;
   let nr = rem.value.len::Int;
   // The two links the header names, measured: park + the leaf's load + the
   // swap + unpark + the op — 30 bytes for the add, 35 for the remainder,
   // each over the same two source bytes.
   Assert::check((gp.size - g5.size) == ((((Emit::ABS_SIZE + Emit::ABS_SIZE) + Emit::ALU_SIZE) + Emit::ABS_SIZE) + Emit::ALU_SIZE), "the add link is park + load + swap + unpark + add");
   Assert::check((gr.size - gp.size) == ((((Emit::ABS_SIZE + Emit::ABS_SIZE) + Emit::ALU_SIZE) + Emit::ABS_SIZE) + Emit::DIV_REM_SIZE), "the remainder link is the same shape, one wider op");
   // C_TEXT carries no padding: the add link already spends every one of the
   // C_TEXT bytes its two source bytes declare, so raising the envelope
   // turns this red — the over-cover direction of Law 4, machine-held.
   Assert::check((gp.size - g5.size) >= (C_TEXT * (np - n5)), "C_TEXT is no larger than a link the emitter really spells");
   // And C_TEXT is NOT a per-link ratio: the remainder link outruns it. The
   // envelope holds over the WHOLE source — the carve prologue, the
   // declarations and the statement spelling emit nothing — never link by
   // link. (The old reading claimed the opposite; the machine refutes it.)
   Assert::check((gr.size - gp.size) > (C_TEXT * (nr - np)), "one link may outrun C_TEXT — the envelope is amortized");
   Assert::check((gr.size - Elf::TEXT_OFF2) <= (C_TEXT * nr), "and the program that spells it still obeys the envelope");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}

test fn the_input_path_keeps_the_shared_refusal_order() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let dup = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet n = 1;\nif n < 1 { 0 } else { 1 }\n}\n"::String<512>, r, ir);
   Assert::check(dup.err == 9, "a name bound twice is the duplicate law");
   let five = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nlet d = 1;\nif n < 1 { 0 } else { c % 3 }\n}\n"::String<512>, r, ir);
   Assert::check(five.err == 14, "the carve's two lets count against the four");
   let unknown = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nif n < 1 { 0 } else { z }\n}\n"::String<512>, r, ir);
   Assert::check(unknown.err == 1, "a name no declaration carries is a shape error");
   let arity = compile_str("mod Main\nconst K: Int = 8;\nfn s(x: Int) -> Int { x + 1 }\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet n = Floor::read_bytes(0, q, K);\nlet c = (Bytes::at(q, 0))::Int;\nif n < 1 { 0 } else { s(c, 1) }\n}\n"::String<512>, r, ir);
   Assert::check(arity.err == 11, "an emitted call matches its declared arity");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

// ── the plex in the frame — the record local's own cells ──────────────────

test fn a_mutable_record_local_occupies_its_rows_words_of_the_plex() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let bare = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\n7\n}\n"::String<512>, r, ir);
   Assert::check(bare.err == 0, "the carve alone compiles");
   Assert::check(u64_at(r, 160) == 8, "and its plex is the carve and nothing else");
   let held = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(held.err == 0, "a mutable record local compiles");
   Assert::check(u64_at(r, 160) == 24, "its two words stand in the plex though both leaves FOLD and one is never read");
   let stored = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut 2;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(stored.err == 0, "a store into one of them compiles");
   Assert::check(u64_at(r, 160) == 24, "and moves no word of the plex — the local was already memory");
   let nested = compile_str("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = Q { h: A { s: 40 }, g: 2 };\nz.h.s with mut 4;\nz.h.s\n}\n"::String<512>, r, ir);
   Assert::check(nested.err == 0, "a nested path stores through the composed offset");
   Assert::check(u64_at(r, 160) == 24, "and the composed row is the same two words");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn a_field_path_resolves_against_the_table_and_nowhere_else() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let nofield = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.c with mut 2;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(nofield.err == 1, "a field no row declares is no address to store at");
   let stops = compile_str("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = Q { h: A { s: 40 }, g: 2 };\nz.h with mut 4;\nz.g\n}\n"::String<512>, r, ir);
   Assert::check(stops.err == 1, "a path that stops on a record names no word");
   let bare = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw\n}\n"::String<512>, r, ir);
   Assert::check(bare.err == 1, "a record is not one number, on the emitted path too");
   let notrow = compile_str("mod Main\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: Int = 4;\nw\n}\n"::String<512>, r, ir);
   Assert::check(notrow.err == 1, "a mutable local's declared type is a RECORD row or nothing");
   let crossed = compile_str("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = A { s: 4 };\nz.g\n}\n"::String<512>, r, ir);
   Assert::check(crossed.err == 1, "the literal's head is the declared row, or it is no shape");
   let short = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4 };\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(short.err == 1, "under-cover refuses at the binder — the fold's own law (Law 4)");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_store_envelope_is_four_and_a_fifth_names_it() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let four = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 1, b: 2 };\nw.a with mut 1;\nw.a with mut 2;\nw.a with mut 3;\nw.a with mut 4;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(four.err == 0, "four stores are the shape");
   let five = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 1, b: 2 };\nw.a with mut 1;\nw.a with mut 2;\nw.a with mut 3;\nw.a with mut 4;\nw.a with mut 5;\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(five.err == 18, "a fifth names the store envelope");
   Assert::check(Eval::MAX_STORES == 4, "the envelope has ONE declaration");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn a_store_widens_the_locals_interval_and_the_exit_law_reads_it() -> Unit {
   let base = Floor::mmap(ELF_SCRATCH + (IR_FIELD)::usize);
   let r = Region { offset: base, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_SCRATCH, size: (IR_FIELD)::usize };
   let byte = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut (Bytes::at(q, 0))::Int % 100;\nw.a + w.b\n}\n"::String<512>, r, ir);
   Assert::check(byte.err == 0, "0..99 joined with the leaves proves 0..199 for the exit");
   let wide = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut (Bytes::at(q, 0))::Int;\nw.a + w.b\n}\n"::String<512>, r, ir);
   Assert::check(wide.err == 2, "0..255 joined with 40 does not fit the exit — refused, never masked");
   let read = compile_str("mod Main\nrecord W { a: Int, b: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut w: W = W { a: 4, b: 40 };\nw.a with mut Floor::read_bytes(0, q, K);\nw.a\n}\n"::String<512>, r, ir);
   Assert::check(read.err == 2, "the kernel's -4095..len joins in whole, and does not fit either");
   Floor::munmap(base, ELF_SCRATCH + (IR_FIELD)::usize);
}

test fn the_record_local_counts_and_writes_byte_for_byte() -> Unit {
   let base = Floor::mmap(ELF_PAIR + (IR_FIELD)::usize);
   let a = Region { offset: base, size: ELF_SCRATCH };
   let b = Region { offset: base + ELF_SCRATCH, size: ELF_SCRATCH };
   let ir = Region { offset: base + ELF_PAIR, size: (IR_FIELD)::usize };
   let g = compile_twice("mod Main\nrecord A { s: Int }\nrecord Q { h: A, g: Int }\nconst K: Int = 8;\nfn main() -> Int {\nlet p = Floor::mmap((K)::usize);\nlet q = Region { offset: p, size: (K)::usize };\nlet mut z: Q = Q { h: A { s: 40 }, g: 2 };\nz.h.s with mut (Bytes::at(q, 0))::Int % 100;\nz.h.s + z.g\n}\n"::String<512>, a, b, ir);
   Assert::check(g.e1 == 0, "the nested store compiles");
   Assert::check(g.e1 == g.e2, "twice, to the same verdict");
   Assert::check(g.s1 == g.s2, "and the same declared size");
   Assert::check(g.same, "the two images are byte-equal");
   Assert::check(g.sealed, "and neither wrote past the size it declared");
   Floor::munmap(base, ELF_PAIR + (IR_FIELD)::usize);
}
