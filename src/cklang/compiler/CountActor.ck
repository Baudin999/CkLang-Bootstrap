// CountActor — ONE Ring seat, as an ordinary actor. Nothing here is special:
// a `provides` head, `let mut` state fields, handlers that mutate them with the
// one mutation operator, and a `receive` slot. It is `Counter` with a job, and
// `AssertActor` is its sibling in the stdlib.
//
// WHAT IT IS FOR. `Ring.ck` streams a source through a fixed set of fixed-size
// blocks; each block handed out is counted by a seat, and the seats' partial
// results merge into the whole source's `Counts` (CLAUDE.md §4). This page is
// the seat: `feed` counts one block through `Ring::part_of` and merges the part
// into THIS INSTANCE'S OWN STATE, which is where the answer accumulates. The
// driver never holds a part — it could not, because an operation cannot hand a
// record back across the boundary (Seat.ck says where that was probed).
//
// THE STATE IS THE CARRY AND THE ACCUMULATOR, and both are what the merge law
// needs:
//
//   · `depth` / `pdepth` / `tdepth` / `in_rec` — the state flowing BETWEEN
//     blocks. A block is counted from the state its predecessor left, which is
//     what makes `merge` defined on adjacent parts at all.
//   · the nine sums — added, because addition is associative.
//   · `tops` and the three `*_pre` / `*_mid` / `*_suf` triples — the segment
//     monoid, so a declaration straddling four blocks is summed across all four
//     and weighed once. Nothing is closed at a block edge.
//
// The fields are twenty-three plain scalars and not one `Part`, for the reason
// `Ring.ck`'s own folds are scalars: `with mut` over a RECORD-typed target does
// not lower in the bootstrap (probed 2026-08-17 — "the `with mut` target … does
// not lower yet"). The MERGE LAW is not respelled here: `feed` calls the same
// `Ring::seg_pre` / `seg_mid` / `seg_suf` the pure fold calls, in the same
// order, so there is exactly one spelling of the composition (Law 2).
//
// THE `receive` SLOT IS THE REGISTRATION. An actor REGISTERS when it starts
// only if it declares a receive set (owner ruling #38); a receive-less actor
// started below a supervisor is TRANSIENT — never registered, region freed at
// its own `spawn`'s end — and therefore holds no state to provide from (E0505).
// So the slot below is what makes this instance persistent, placed and
// reachable. `Block` names the window a seat is handed, and nothing sends it:
// the driver calls `feed` synchronously, because a measure pass has to answer
// before the caller can size a table. The slot is a declaration, not a dead
// handler — it is what puts this instance in the registry.
//
// NOTHING HERE ALLOCATES. The seat's memory is this instance's declared fields,
// sized by the record fold the compiler computes (`actor_size = header +
// sizeof(state)`, docs/sizes.md) and located by its placed field. The source is
// read where it already stands; the seat holds the answer, not the bytes.

mod CountActor

// The message a seat is handed: which window of the source it is to count.
// Declared OUTSIDE the actor, as every message type is (CLAUDE.md §4).
record Block {
  from: Int,
  block: Int,
}

actor CountActor provides Seat {
  // The carry — the state flowing between blocks.
  let mut depth: Int = 0;
  let mut pdepth: Int = 0;
  let mut tdepth: Int = 0;
  let mut in_rec: Int = 0;

  // The accumulator: the sums.
  let mut n_tokens: Int = 0;
  let mut n_consts: Int = 0;
  let mut n_fns: Int = 0;
  let mut n_records: Int = 0;
  let mut n_fields: Int = 0;
  let mut n_lets: Int = 0;
  let mut n_params: Int = 0;
  let mut n_stores: Int = 0;
  let mut n_lists: Int = 0;

  // The accumulator: the segment monoid, one triple per per-declaration
  // maximum, and the one flag that says whether a declaration boundary has been
  // crossed at all.
  let mut tops: Int = 0;
  let mut f_pre: Int = 0;
  let mut f_mid: Int = 0;
  let mut f_suf: Int = 0;
  let mut l_pre: Int = 0;
  let mut l_mid: Int = 0;
  let mut l_suf: Int = 0;
  let mut p_pre: Int = 0;
  let mut p_mid: Int = 0;
  let mut p_suf: Int = 0;

  fn spawn() -> Unit {}

  // The registration slot — see the header. A seat is handed a window; the
  // window is what `feed` counts.
  fn receive<Block>(m: Block) -> Unit {}

  // Begin one stream: back to the identity part. `open` is what makes the seat
  // reusable across streams without remembering one — the same buffer discipline
  // the Ring itself has, one level up.
  fn open() -> Unit {
    depth with mut 0;
    pdepth with mut 0;
    tdepth with mut 0;
    in_rec with mut 0;
    n_tokens with mut 0;
    n_consts with mut 0;
    n_fns with mut 0;
    n_records with mut 0;
    n_fields with mut 0;
    n_lets with mut 0;
    n_params with mut 0;
    n_stores with mut 0;
    n_lists with mut 0;
    tops with mut 0;
    f_pre with mut 0;
    f_mid with mut 0;
    f_suf with mut 0;
    l_pre with mut 0;
    l_mid with mut 0;
    l_suf with mut 0;
    p_pre with mut 0;
    p_mid with mut 0;
    p_suf with mut 0;
  }

  // Count one block and merge it in. The ORDER of the three stores per segment
  // is the composition's own order — `mid` reads the old `suf` and the old
  // `tops`, `pre` reads the old `tops`, and `tops` moves last, after all three
  // segments. Written any other way the accumulator would read a value the
  // merge had already moved, and the answer would depend on the split.
  fn feed(src: Region, len: Int, from: Int, block: Int) -> Int {
    let p = Ring::part_of(src, len, from, block, depth, pdepth, tdepth, in_rec);
    n_tokens with mut (n_tokens + p.tokens);
    n_consts with mut (n_consts + p.consts);
    n_fns with mut (n_fns + p.fns);
    n_records with mut (n_records + p.records);
    n_fields with mut (n_fields + p.fields);
    n_lets with mut (n_lets + p.lets);
    n_params with mut (n_params + p.params);
    n_stores with mut (n_stores + p.stores);
    n_lists with mut (n_lists + p.lists);
    f_mid with mut Ring::seg_mid(f_mid, tops, f_suf, p.f_mid, p.tops, p.f_pre);
    f_pre with mut Ring::seg_pre(f_pre, tops, p.f_pre);
    f_suf with mut Ring::seg_suf(f_suf, p.tops, p.f_suf);
    l_mid with mut Ring::seg_mid(l_mid, tops, l_suf, p.l_mid, p.tops, p.l_pre);
    l_pre with mut Ring::seg_pre(l_pre, tops, p.l_pre);
    l_suf with mut Ring::seg_suf(l_suf, p.tops, p.l_suf);
    p_mid with mut Ring::seg_mid(p_mid, tops, p_suf, p.p_mid, p.tops, p.p_pre);
    p_pre with mut Ring::seg_pre(p_pre, tops, p.p_pre);
    p_suf with mut Ring::seg_suf(p_suf, p.tops, p.p_suf);
    tops with mut Count::max_of(tops, p.tops);
    depth with mut p.out_depth;
    pdepth with mut p.out_pdepth;
    tdepth with mut p.out_tdepth;
    in_rec with mut p.out_rec;
    p.end
  }

  // The thirteen numbers. `bytes` is not among them: it is the caller's own
  // `len`, and a seat that answered with a length it was told would be a
  // counter reporting its input back.
  fn tokens() -> Int { n_tokens }
  fn consts() -> Int { n_consts }
  fn fns() -> Int { n_fns }
  fn records() -> Int { n_records }
  fn fields() -> Int { n_fields }
  fn lets() -> Int { n_lets }
  fn params() -> Int { n_params }
  fn stores() -> Int { n_stores }
  fn lists() -> Int { n_lists }

  // The three maxima: the widest of the joined segment's three runs, which is
  // where the straddling declaration is finally weighed.
  fn fields_max() -> Int { Ring::seg_whole(f_pre, f_mid, f_suf) }
  fn lets_max() -> Int { Ring::seg_whole(l_pre, l_mid, l_suf) }
  fn params_max() -> Int { Ring::seg_whole(p_pre, p_mid, p_suf) }

  // The run owner's explicit kill (owner ruling #39). `stop()` deregisters this
  // instance, and program exit IS the registry emptying — so this is what lets a
  // program that holds a seat end rather than idle forever.
  fn halt() -> Unit {
    stop();
  }
}
