mod Ring

// The Ring measure pass — bodies and cells. The declarations and the module's
// whole doc are Ring.ckh's (Law 2: one declaration, and the header is where it
// stands).
//
// Nothing calls this module yet, exactly as nothing calls `Count` yet: the
// counted actual replaces a hand-picked cap only once every table is built
// from it. Its cells are the whole of its claim (Law 3), and its oracle is
// free — `Count::count` walks the same source sequentially and the two answers
// must be the same numbers.

// ── the leaves ────────────────────────────────────────────────────────────

fn min_of(a: Int, b: Int) -> Int = if a < b { a } else { b }

// Which seat block `i` is handed out in. The Ring is a cycle: seat `s` holds
// block `i`, then block `i + RING_BLOCKS` OVER-WRITES it. There is no free
// list, no watermark and no reset — the next block's bytes simply stand where
// the last block's stood.
fn seat(i: Int) -> Int = i - ((i / RING_BLOCKS) * RING_BLOCKS)

// ── the segment monoid ────────────────────────────────────────────────────
// A per-declaration maximum cannot be a number on a block, because the
// declaration it measures may start three blocks back and end two blocks on.
// It is a SEGMENT — `pre`, `mid`, `suf`, `tops` — and these four fns are its
// composition. They are branch-free on purpose: a branch per case is four
// chances to get one case wrong, and the arithmetic below is the same law
// written once.
//
//   tops == 0 → the block holds no declaration boundary: `pre == suf` is the
//   whole run and `mid` is 0. Every formula below preserves that invariant,
//   which is what makes the empty part a true identity.

// The prefix run: `a`'s own, extended by `b`'s only when `a` never closed a
// declaration.
fn seg_pre(a_pre: Int, a_tops: Int, b_pre: Int) -> Int = a_pre + ((1 - a_tops) * b_pre)

// The suffix run: `b`'s own, extended by `a`'s only when `b` never opened one.
fn seg_suf(a_suf: Int, b_tops: Int, b_suf: Int) -> Int = b_suf + ((1 - b_tops) * a_suf)

// The widest declaration wholly inside the joined segment: either side's own,
// or the one that STRADDLES the boundary — `a.suf + b.pre`, which is a whole
// declaration only when both sides carry a boundary of their own. When one
// side does not, that run is not a closed declaration and belongs to `pre` or
// `suf` instead, so the join contributes 0 and cannot invent a maximum.
fn seg_mid(a_mid: Int, a_tops: Int, a_suf: Int, b_mid: Int, b_tops: Int, b_pre: Int) -> Int =
   Count::max_of(Count::max_of(a_mid, b_mid), ((a_tops * b_tops) * (a_suf + b_pre)))

// The whole source's maximum, once every block has merged: the widest of the
// three runs. The prefix IS weighed — `Count::count` folds the run standing
// before the first declaration into the maximum at that first keyword, and an
// exact answer is exact in both directions (Law 4).
fn seg_whole(pre: Int, mid: Int, suf: Int) -> Int =
   Count::max_of(Count::max_of(pre, mid), suf)

// ── one block ─────────────────────────────────────────────────────────────
// The walk of ONE seat's block. It is `Count::count`'s loop over a window
// instead of over the whole source, weighing every token through the ONE law
// (`Count::weigh`) and reporting a segment where the sequential walk reports a
// running maximum.
//
// THE WINDOW IS NOT THE EXTENT. The loop runs while `pos < to`; a token whose
// first byte falls inside the window is consumed WHOLE, so the block's
// consumed extent is the token boundary at or past `to`. That is `Part.end`
// and it is where the next block opens. No lexeme is split, none is counted
// twice, none is lost — and because every block consumes at least one token,
// every block consumes at least one byte, which is why the stream terminates.
//
// The bound is `Lexer::MAX_SOURCE`, for `Count::count`'s own reason: one turn
// per byte at worst, and a window never stands past the source envelope the
// caller already refused past. `while<N>` takes an integer LITERAL and no
// const expression (E0124), so the number is spelled and `the_walk_bound_is_
// the_sources_own_envelope` pins it.
//
// Every counter is a plain Int in the frame: `with mut` over a RECORD-typed
// local does not lower in the bootstrap (probed 2026-08-17 — the `with mut`
// target "does not lower yet: mutation covers an actor `state` field … and a
// `let mut` local"), so the state is scalars and the `Part` plex is composed
// once, at the end.

fn part_of(src: Region, len: Int, from: Int, block: Int, d0: Int, p0: Int, t0: Int, r0: Int) -> Part {
   let to = min_of(from + block, len);
   let mut pos: Int = from;
   let mut depth: Int = d0;
   let mut pdepth: Int = p0;
   let mut tdepth: Int = t0;
   let mut in_rec: Int = r0;
   let mut tops: Int = 0;
   let mut tokens: Int = 0;
   let mut consts: Int = 0;
   let mut fns: Int = 0;
   let mut records: Int = 0;
   let mut fields: Int = 0;
   let mut lets: Int = 0;
   let mut params: Int = 0;
   let mut stores: Int = 0;
   let mut lists: Int = 0;
   let mut cur_f: Int = 0;
   let mut cur_l: Int = 0;
   let mut cur_p: Int = 0;
   let mut f_pre: Int = 0;
   let mut f_mid: Int = 0;
   let mut l_pre: Int = 0;
   let mut l_mid: Int = 0;
   let mut p_pre: Int = 0;
   let mut p_mid: Int = 0;
   while<65536> pos < to {
      let t = Lexer::next_token(src, len, pos);
      let w = Count::weigh(src, t, depth, pdepth, tdepth, in_rec);
      tokens with mut tokens + w.tok;
      // The FIRST top-level keyword of this block closes the prefix run; every
      // later one closes a declaration that stands wholly inside. Both read
      // the OLD `tops` and the OLD running counters, so both are weighed
      // before either the counters reset or `tops` moves.
      f_pre with mut (f_pre + (((w.top * (1 - tops)) * cur_f)));
      f_mid with mut Count::max_of(f_mid, ((w.top * tops) * cur_f));
      l_pre with mut (l_pre + (((w.top * (1 - tops)) * cur_l)));
      l_mid with mut Count::max_of(l_mid, ((w.top * tops) * cur_l));
      p_pre with mut (p_pre + (((w.top * (1 - tops)) * cur_p)));
      p_mid with mut Count::max_of(p_mid, ((w.top * tops) * cur_p));
      tops with mut Count::max_of(tops, w.top);
      cur_f with mut ((1 - w.top) * cur_f);
      cur_l with mut ((1 - w.top) * cur_l);
      cur_p with mut ((1 - w.top) * cur_p);
      consts with mut consts + w.consts;
      fns with mut fns + w.fns;
      records with mut records + w.records;
      in_rec with mut w.next_rec;
      fields with mut fields + w.field;
      cur_f with mut cur_f + w.field;
      params with mut params + w.param;
      cur_p with mut cur_p + w.param;
      lets with mut lets + w.binder;
      cur_l with mut cur_l + w.binder;
      stores with mut stores + w.store;
      lists with mut lists + w.list;
      depth with mut depth + w.dbrace;
      pdepth with mut pdepth + w.dparen;
      tdepth with mut tdepth + w.dpipe;
      pos with mut t.span.end;
   }
   // The suffix run is what is still open at the block's edge — always the
   // running counter. The prefix is the run before the first keyword, which is
   // that same counter when the block held no keyword at all: that is the
   // `(1 - tops)` term, and it is what keeps `pre == suf` on a block with no
   // boundary.
   Part {
      from: from,
      end: pos,
      in_depth: d0,
      in_pdepth: p0,
      in_tdepth: t0,
      in_rec: r0,
      out_depth: depth,
      out_pdepth: pdepth,
      out_tdepth: tdepth,
      out_rec: in_rec,
      tokens: tokens,
      consts: consts,
      fns: fns,
      records: records,
      fields: fields,
      lets: lets,
      params: params,
      stores: stores,
      lists: lists,
      tops: tops,
      f_pre: f_pre + ((1 - tops) * cur_f),
      f_mid: f_mid,
      f_suf: cur_f,
      l_pre: l_pre + ((1 - tops) * cur_l),
      l_mid: l_mid,
      l_suf: cur_l,
      p_pre: p_pre + ((1 - tops) * cur_p),
      p_mid: p_mid,
      p_suf: cur_p,
   }
}

// ── the merge ─────────────────────────────────────────────────────────────
// Composition of two adjacent morphisms: `a`'s in-state, `b`'s out-state, the
// sums added, the segments joined. Associative — `the_merge_is_associative`
// is the machine's word on it — which is the one law that lets a seat finish
// in any order and lets the merge tree be shaped any way.

fn merge(a: Part, b: Part) -> Part =
   Part {
      from: a.from,
      end: b.end,
      in_depth: a.in_depth,
      in_pdepth: a.in_pdepth,
      in_tdepth: a.in_tdepth,
      in_rec: a.in_rec,
      out_depth: b.out_depth,
      out_pdepth: b.out_pdepth,
      out_tdepth: b.out_tdepth,
      out_rec: b.out_rec,
      tokens: a.tokens + b.tokens,
      consts: a.consts + b.consts,
      fns: a.fns + b.fns,
      records: a.records + b.records,
      fields: a.fields + b.fields,
      lets: a.lets + b.lets,
      params: a.params + b.params,
      stores: a.stores + b.stores,
      lists: a.lists + b.lists,
      tops: Count::max_of(a.tops, b.tops),
      f_pre: seg_pre(a.f_pre, a.tops, b.f_pre),
      f_mid: seg_mid(a.f_mid, a.tops, a.f_suf, b.f_mid, b.tops, b.f_pre),
      f_suf: seg_suf(a.f_suf, b.tops, b.f_suf),
      l_pre: seg_pre(a.l_pre, a.tops, b.l_pre),
      l_mid: seg_mid(a.l_mid, a.tops, a.l_suf, b.l_mid, b.tops, b.l_pre),
      l_suf: seg_suf(a.l_suf, b.tops, b.l_suf),
      p_pre: seg_pre(a.p_pre, a.tops, b.p_pre),
      p_mid: seg_mid(a.p_mid, a.tops, a.p_suf, b.p_mid, b.tops, b.p_pre),
      p_suf: seg_suf(a.p_suf, b.tops, b.p_suf),
   }

// ── the stream ────────────────────────────────────────────────────────────
// The source through the Ring: block `i` is handed out in seat `seat(i)`, one
// `CountActor` seat counts it, and the part merges into the running answer.
// The accumulator is the identity part — every sum 0, `tops` 0, every segment
// 0 — and `seg_pre`/`seg_mid`/`seg_suf` are written so that IS an identity.
//
// The merge is spelled field by field for the same reason `part_of`'s counters
// are scalars: `acc with mut merge(acc, p)` over a RECORD-typed local does not
// lower in the bootstrap. The ORDER of the three stores per segment is the
// composition's own order — `mid` reads the old `suf` and the old `tops`,
// `pre` reads the old `tops`, and `tops` moves last, after all three segments.

fn ring_count_at(src: Region, len: Int, block: Int) -> Counts {
   let mut pos: Int = 0;
   let mut depth: Int = 0;
   let mut pdepth: Int = 0;
   let mut tdepth: Int = 0;
   let mut in_rec: Int = 0;
   let mut tops: Int = 0;
   let mut tokens: Int = 0;
   let mut consts: Int = 0;
   let mut fns: Int = 0;
   let mut records: Int = 0;
   let mut fields: Int = 0;
   let mut lets: Int = 0;
   let mut params: Int = 0;
   let mut stores: Int = 0;
   let mut lists: Int = 0;
   let mut f_pre: Int = 0;
   let mut f_mid: Int = 0;
   let mut f_suf: Int = 0;
   let mut l_pre: Int = 0;
   let mut l_mid: Int = 0;
   let mut l_suf: Int = 0;
   let mut p_pre: Int = 0;
   let mut p_mid: Int = 0;
   let mut p_suf: Int = 0;
   while<65536> pos < len {
      let p = part_of(src, len, pos, block, depth, pdepth, tdepth, in_rec);
      tokens with mut tokens + p.tokens;
      consts with mut consts + p.consts;
      fns with mut fns + p.fns;
      records with mut records + p.records;
      fields with mut fields + p.fields;
      lets with mut lets + p.lets;
      params with mut params + p.params;
      stores with mut stores + p.stores;
      lists with mut lists + p.lists;
      f_mid with mut seg_mid(f_mid, tops, f_suf, p.f_mid, p.tops, p.f_pre);
      f_pre with mut seg_pre(f_pre, tops, p.f_pre);
      f_suf with mut seg_suf(f_suf, p.tops, p.f_suf);
      l_mid with mut seg_mid(l_mid, tops, l_suf, p.l_mid, p.tops, p.l_pre);
      l_pre with mut seg_pre(l_pre, tops, p.l_pre);
      l_suf with mut seg_suf(l_suf, p.tops, p.l_suf);
      p_mid with mut seg_mid(p_mid, tops, p_suf, p.p_mid, p.tops, p.p_pre);
      p_pre with mut seg_pre(p_pre, tops, p.p_pre);
      p_suf with mut seg_suf(p_suf, p.tops, p.p_suf);
      tops with mut Count::max_of(tops, p.tops);
      depth with mut p.out_depth;
      pdepth with mut p.out_pdepth;
      tdepth with mut p.out_tdepth;
      in_rec with mut p.out_rec;
      pos with mut p.end;
   }
   Counts {
      bytes: len,
      tokens: tokens,
      consts: consts,
      fns: fns,
      records: records,
      fields: fields,
      fields_max: seg_whole(f_pre, f_mid, f_suf),
      lets: lets,
      lets_max: seg_whole(l_pre, l_mid, l_suf),
      params: params,
      params_max: seg_whole(p_pre, p_mid, p_suf),
      stores: stores,
      lists: lists,
   }
}

fn ring_count(src: Region, len: Int) -> Counts = ring_count_at(src, len, BLOCK_BYTES)

// ── cells — the machine's word (Law 3) ────────────────────────────────────

// A cell's source is a literal, so it is a `String<512>` — `Gen::gsrc`'s own
// pattern: the String rep IS the two-word descriptor a Region is carved from.
fn rsrc(s: String<512>) -> Region = Region { offset: s.value.position, size: s.value.len }

// The two answers over the one source, at an explicit split.
fn ring_of(s: String<512>, block: Int) -> Counts = ring_count_at(rsrc(s), s.value.len::Int, block)

fn seq_of(s: String<512>) -> Counts = Count::count(rsrc(s), s.value.len::Int)

// The oracle comparison: THIRTEEN numbers, every one of them. A comparison
// that checked a subset would pass a pass that miscounts the rest.
fn same(a: Counts, b: Counts) -> Bool =
   ((((a.bytes == b.bytes) && (a.tokens == b.tokens)) &&
     ((a.consts == b.consts) && (a.fns == b.fns))) &&
    (((a.records == b.records) && (a.fields == b.fields)) &&
     ((a.fields_max == b.fields_max) && (a.lets == b.lets)))) &&
   ((((a.lets_max == b.lets_max) && (a.params == b.params)) &&
     ((a.params_max == b.params_max) && (a.stores == b.stores))) &&
    (a.lists == b.lists))

// One source, the sequential truth, and the Ring at five splits: one byte per
// block, three, seven, sixteen, and the Ring's own `BLOCK_BYTES`. One and
// three are the adversarial ones — they cut inside almost every lexeme's
// window — and 256 is the shape the pass actually runs at.
fn agrees_at_every_split(s: String<512>) -> Bool {
   let sq = seq_of(s);
   ((((same(ring_of(s, 1), sq) && same(ring_of(s, 3), sq)) &&
      (same(ring_of(s, 7), sq) && same(ring_of(s, 16), sq))) &&
     same(ring_of(s, BLOCK_BYTES), sq)) &&
    same(ring_count(rsrc(s), s.value.len::Int), sq))
}

// The `Part` comparison the associativity cell asserts on: every field, both
// directions.
fn part_same(a: Part, b: Part) -> Bool =
   (((((a.from == b.from) && (a.end == b.end)) &&
      ((a.in_depth == b.in_depth) && (a.in_pdepth == b.in_pdepth))) &&
     (((a.in_tdepth == b.in_tdepth) && (a.in_rec == b.in_rec)) &&
      ((a.out_depth == b.out_depth) && (a.out_pdepth == b.out_pdepth)))) &&
   (((((a.out_tdepth == b.out_tdepth) && (a.out_rec == b.out_rec)) &&
      ((a.tokens == b.tokens) && (a.consts == b.consts))) &&
     (((a.fns == b.fns) && (a.records == b.records)) &&
      ((a.fields == b.fields) && (a.lets == b.lets)))) &&
    ((((a.params == b.params) && (a.stores == b.stores)) &&
      ((a.lists == b.lists) && (a.tops == b.tops))) &&
     (((a.f_pre == b.f_pre) && (a.f_mid == b.f_mid)) &&
      ((a.f_suf == b.f_suf) && (a.l_pre == b.l_pre)))))) &&
   ((((a.l_mid == b.l_mid) && (a.l_suf == b.l_suf)) &&
     ((a.p_pre == b.p_pre) && (a.p_mid == b.p_mid))) &&
    (a.p_suf == b.p_suf))

test fn the_ring_is_its_blocks() -> Unit {
   Assert::check(RING_BYTES == (RING_BLOCKS * BLOCK_BYTES),
      "the Ring's placed extent is its block count times its block size, and nothing else");
   Assert::check(RING_BLOCKS == 4,
      "four seats: the smallest power of two whose merge tree has two levels, a pair of pairs");
   Assert::check(BLOCK_BYTES == 256,
      "and a 256-byte window, so the largest admissible source is 256 blocks");
}

test fn the_seats_cycle_and_are_over_written() -> Unit {
   Assert::check(((seat(0) == 0) && (seat(1) == 1)) && ((seat(2) == 2) && (seat(3) == 3)),
      "the first four blocks take the four seats in order");
   Assert::check(seat(4) == seat(0) && seat(7) == seat(3),
      "and the fifth block OVER-WRITES the first seat — never a fifth seat, never a free list");
   Assert::check(seat(255) == seat(3),
      "the last block of a full envelope stands in a seat that has held sixty-three blocks before it");
}

test fn the_walk_bound_is_the_sources_own_envelope() -> Unit {
   Assert::check(Lexer::MAX_SOURCE == 65536,
      "the integer literal both `while<N>`s demand is the source envelope itself");
   // The law that makes the block walk terminate, and makes the bound exact:
   // a block consumes at least one TOKEN, hence at least one byte, however
   // small its window.
   let p = part_of(rsrc("(((())))"::String<512>), 8, 0, 1, 0, 0, 0, 0);
   Assert::check(p.end == 1 && p.tokens == 1,
      "a one-byte window consumes exactly the one token that opens in it");
   let q = part_of(rsrc("\"aaaaaaaaaaaa\" x"::String<512>), 16, 0, 1, 0, 0, 0, 0);
   Assert::check(q.end == 14 && q.tokens == 1,
      "and a lexeme longer than the window is consumed WHOLE — a token belongs to the block its first byte falls in");
}

test fn an_empty_source_streams_nothing() -> Unit {
   let c = ring_of(""::String<512>, BLOCK_BYTES);
   Assert::check(c.bytes == 0 && c.tokens == 0, "no block is handed out at all");
   Assert::check((c.fields_max == 0 && c.lets_max == 0) && c.params_max == 0,
      "and the identity part is a true identity: the maximum over nothing is nothing");
   let ok = same(c, seq_of(""::String<512>));
   Assert::check(ok, "which is what the sequential walk says too");
}

test fn the_ring_path_is_the_sequential_walk() -> Unit {
   // Count.ck's own cell sources, every one of them, through the Ring.
   let a = agrees_at_every_split("fn f() -> Int = 1"::String<512>);
   Assert::check(a, "the one-fn source counts the same however it is split");
   let b = agrees_at_every_split("mod M const A: Int = 1 const B: Int = 2 record R { x: Int, y: Int } fn f(a: Int) -> Int = a fn g(a: Int, b: Int) -> Int { let s = a + b; s } fn h() -> Int = 0"::String<512>);
   Assert::check(b, "and the whole module — six declarations over 158 bytes");
   let c = agrees_at_every_split("record A { p: Int } record B { p: Int, q: Int, r: Int }"::String<512>);
   Assert::check(c, "and two records whose widest is the second");
   let d = agrees_at_every_split("// fn f() const A record R\nfn g() -> Int = 1"::String<512>);
   Assert::check(d, "and a source whose first block is entirely trivia");
   let e = agrees_at_every_split("const S: String = \"fn record const let with List\""::String<512>);
   Assert::check(e, "and one whose declaration words all stand inside ONE string token");
   let f = agrees_at_every_split("fn f() -> Int { let mut n: Int = 0; n with mut n + 1; n with mut n + 2; n }"::String<512>);
   Assert::check(f, "and a body of stores");
   let g = agrees_at_every_split("record R { xs: List<Int, 4>, ys: List<Int, 4> } fn f(zs: List<Int, 8>) -> Int = 0"::String<512>);
   Assert::check(g, "and three List spellings across a record and a signature");
   let h = agrees_at_every_split("fn f(p: (| a: Int, b: Int |)) -> Int = 0"::String<512>);
   Assert::check(h, "and a sealed tuple inside a signature, whose own depth no split disturbs");
}

test fn a_long_source_spans_many_blocks_and_the_answer_does_not_move() -> Unit {
   // 300-odd bytes: more than one `BLOCK_BYTES` window, and at block size 1 it
   // is one block per byte — the same answer both times, and at every size
   // between.
   let s = "mod L record A { a: Int, b: Int, c: Int } record B { p: Int } fn one(x: Int, y: Int) -> Int { let u = x; let v = y; let w = u + v; w } fn two(a: Int, b: Int, c: Int, d: Int) -> Int = a fn three() -> Int { let q = 1; q } const K: Int = 7 record C { m: List<Int, 2>, n: List<Int, 2>, o: Int, p: Int }"::String<512>;
   let sq = seq_of(s);
   Assert::check(sq.bytes > BLOCK_BYTES,
      "the source stands past one block, so the Ring really does cycle a seat");
   let ok = agrees_at_every_split(s);
   Assert::check(ok, "and every split of it — one byte per block through the whole window — is the one answer");
   let wide = ring_of(s, 16);
   Assert::check(wide.records == 3 && wide.fns == 3, "three records and three fns, streamed");
   Assert::check(wide.fields_max == 4 && wide.params_max == 4,
      "the widest record and the widest signature, each found across the blocks it straddles");
   Assert::check(wide.lets_max == 3, "and the deepest body's three binders, counted as one declaration");
}

test fn a_declaration_straddling_a_boundary_is_weighed_once_and_whole() -> Unit {
   // The adversarial shape: a wide record whose fields fall in different
   // blocks, standing between two narrow ones. Closing it at a block edge
   // would report 2; summing it into a neighbour would report 5.
   let s = "record A { a: Int } record W { p: Int, q: Int, r: Int, s: Int } record B { b: Int }"::String<512>;
   let sq = seq_of(s);
   Assert::check(sq.fields == 6 && sq.fields_max == 4,
      "six fields, and the widest single record is four");
   let ok = agrees_at_every_split(s);
   Assert::check(ok, "and the Ring finds the same four at every split — nothing is closed at an edge");
   let cut = ring_of(s, 5);
   Assert::check(cut.fields_max == 4,
      "five bytes per block cuts the wide record into a dozen pieces, and the maximum is still its own");
}

test fn the_merge_is_associative() -> Unit {
   // Three adjacent parts of one real source, merged both ways. This is THE
   // law: it is what makes the answer independent of which seat finished
   // first and of how the merge tree is shaped.
   let s = "record W { p: Int, q: Int, r: Int } fn g(a: Int, b: Int) -> Int { let x = a; let y = b; x + y }"::String<512>;
   let r = rsrc(s);
   let n = s.value.len::Int;
   let p0 = part_of(r, n, 0, 24, 0, 0, 0, 0);
   let p1 = part_of(r, n, p0.end, 24, p0.out_depth, p0.out_pdepth, p0.out_tdepth, p0.out_rec);
   let p2 = part_of(r, n, p1.end, 24, p1.out_depth, p1.out_pdepth, p1.out_tdepth, p1.out_rec);
   let left = merge(merge(p0, p1), p2);
   let right = merge(p0, merge(p1, p2));
   let ok = part_same(left, right);
   Assert::check(ok, "(p0 ⊗ p1) ⊗ p2 is p2 merged into p0 ⊗ (p1 ⊗ p2), field for field");
   Assert::check(left.from == 0 && left.end == p2.end,
      "and the composed part spans the three blocks it was made of");
   Assert::check(left.in_depth == 0 && left.out_depth == p2.out_depth,
      "carrying the first block's in-state and the last block's out-state");
}

test fn the_empty_part_is_an_identity_on_both_sides() -> Unit {
   // The accumulator `ring_count_at` starts from. If it were not a true
   // identity the first block's answer would be wrong, and only on sources
   // that open with a declaration.
   let s = "record W { p: Int, q: Int, r: Int } fn h() -> Int = 0"::String<512>;
   let r = rsrc(s);
   let n = s.value.len::Int;
   let p = part_of(r, n, 0, n, 0, 0, 0, 0);
   let zero = part_of(r, 0, 0, 1, 0, 0, 0, 0);
   Assert::check(zero.tokens == 0 && zero.tops == 0, "the empty part counts nothing and closes nothing");
   let l = merge(zero, p);
   let ok_l = (((l.tops == p.tops) && (l.f_pre == p.f_pre)) && ((l.f_mid == p.f_mid) && (l.f_suf == p.f_suf))) && (l.tokens == p.tokens);
   Assert::check(ok_l, "merging it in front of a part changes nothing");
   let rr = merge(p, zero);
   let ok_r = (((rr.tops == p.tops) && (rr.f_pre == p.f_pre)) && ((rr.f_mid == p.f_mid) && (rr.f_suf == p.f_suf))) && (rr.tokens == p.tokens);
   Assert::check(ok_r, "and merging it behind one changes nothing either");
}

test fn a_token_straddling_a_boundary_is_counted_exactly_once() -> Unit {
   // A string literal wider than the block, holding every declaration word.
   // Split it anywhere: the token is one token, in one block, counted once —
   // and none of the words inside it declares anything.
   let s = "const S: String = \"fn record const let with List fn record const let with List\" fn after() -> Int = 0"::String<512>;
   let sq = seq_of(s);
   Assert::check(sq.consts == 1 && sq.fns == 1, "one const and one fn stand outside the quotes");
   Assert::check((sq.records == 0 && sq.lets == 0) && (sq.stores == 0 && sq.lists == 0),
      "and nothing the quoted bytes spell is a declaration");
   let ok = agrees_at_every_split(s);
   Assert::check(ok, "the Ring says the same at every split — a lexeme is never cut in two");
}
