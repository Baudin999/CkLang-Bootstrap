// primes_actor_garage_wheel_v3 — the WHEEL-30030 sibling of
// `corpus/primes_actor_garage_wheel_v1` (see its header for the wheel-30
// story and v4's for the chassis). The wheel grows from 2·3·5 to
// 2·3·5·7·11·13 = 30,030: six primes baked in, φ(30030) = 5,760 residues own
// the walk, and a pass strikes ~149,302 composites where wheel-30 struck
// ~320k — the same-class shape as the drag race's fastest C entry
// (danielspaangberg_5760of30030_owrb, ~72.6k passes on this machine), which
// this entry chases.
//
// The LAYOUT trades v1's compaction for owrb's simplicity: 5,760 residues
// don't pack into a byte-per-block, so the flag region covers ALL ODD
// numbers — bit i is candidate 2i+1, 500,000 bits below 1,000,000, 62,500
// live bytes (allocated as 62,528 = 7,816 whole words so the clear and count
// walks need no tail — the 28 pad bytes are cleared, never struck, and count
// zero). Non-resident odd bits exist but are NEVER touched: a strike is
// f·m with both factors wheel-resident, so every struck bit is a resident
// bit — which is exactly what lets the count stay v1's word-grain SWAR walk
// over the whole region instead of owrb's bit-by-bit resident scan.
//
// Everything the wheel needs is pure CkLang over leaves the floor already
// has:
//
//   * the wheel's SHAPE lives in a 5,760-byte steps Region computed ONCE in
//     `spawn`, off the clock: a 30,030-byte scratch marks the odd multiples
//     of 3/5/7/11/13 (five exact-bound loops), one branchless walk collects
//     the HALF-GAPS between consecutive residents (max gap 22 — the
//     Jacobsthal bound for 13# — so a half-gap is at most 11, one u8), and
//     the scratch is released before the race starts. Data in a Region,
//     computed by the language, not tabled in the compiler.
//   * a strike walk needs no magic divides at all: for factor f at wheel
//     index fi, the first strike is bit (f·f)>>1, and advancing the
//     multiplier m by gap g moves the bit cursor by exactly f·g/2 — one u8
//     load, one multiply, one add per strike. The mask is
//     `ishl(1, i & 7)` (v4's probe idiom), the byte `i >> 3`.
//   * the factor loop IS the wheel: f advances resident-to-resident by the
//     same steps table (fi never wraps — the last factor is 997, deep inside
//     block 0), and the sel-scaled-limit trick is v1's verbatim: a composite
//     f pays the (tiny) setup and its walk condition is false from the
//     start, so the skip is arithmetic, not a branch around the call.
//
// The chassis is v1/v4's, unchanged where it won: one `os_acquire` in
// `spawn`, flag region recycled, in-place word-grain `clear` (4 stores/iter,
// 1,954 exact quads), word-grain SWAR count walk with the ladder inline, two
// words per iteration (3,908 exact pairs), two independent partial sums,
// cursors in `let mut` registers.
//
// The count: clear resident bits = candidate 1 (never struck — the first
// strike of any factor is f² ≥ 289) + the 78,492 primes in [17, 10^6). With
// R = 191,808 resident candidates below 1,000,000 (33 full blocks × 5,760
// + 1,728 in the 9,009-residue tail — COUNTED at setup from the scratch, not
// trusted as a literal) and every set bit resident:
//   count = 6 + (R - set - 1) = (R + 5) - set.
// The per-pass validator still demands exactly 78,498 — a wrong count (or a
// wrong R) raises on the first pass and no score posts. The steps table's
// own shape is guarded too: setup raises unless exactly 5,760 gaps emerged.
//
// Our line is `cklang;<passes>;<seconds>;1;algorithm=wheel,faithful=yes,bits=1`
// — same storage discipline (one bit per odd candidate), same per-pass
// validation, same honest class tag as v1: a bigger wheel is still `wheel`.
//
// Measured (2026-07-18, same-core INTERLEAVED 5 s races, i9-14900KS P-core
// pinned, `--opt speed`, every pass 78,498-validated, post-turbofish-§1b
// toolchain): 54,277 / 53,926 passes vs v1's 53,858 / 54,033 on the same
// runs — the wheel's 2.15× fewer strikes buy back almost exactly what its
// costlier strike spends (a table step, a multiply and a computed mask per
// strike, against v1's constant advance and fixed class masks, plus a 2×
// clear/count region). The same-class C reference
// (danielspaangberg_5760of30030_owrb, gcc -Ofast -funroll-all-loops) ran
// 73,425 / 73,557 interleaved with these — ×1.36. Where that gap lives,
// read from the emitted code, is CODEGEN not class: the turn body still
// reloads the flag-region base and one table base from the stack each turn
// (regalloc spills around the bound-trap call), the bounded loop pays its
// counter and trap check per turn, and there is no unroller to reassociate
// the serial walk the way gcc does. The shape was reached by measurement,
// each step a same-day 5 s race: serial walk 38,807 → doubled table kills
// the wrap select 45,281 → 8 interleaved chains 48,106 (turn body SPILLS —
// 74 stack refs in the strike fn) → redundant `band` dropped before `ishl`
// 49,963 → FOUR chains (the register file's width) 53,721 → epilogue split
// into `drain_5760` (frees `steps` from the hot live set) 54,675. One
// measured REJECT, not to be re-tried: double-pumping 8 strikes through 4
// cursors re-spilled the body and ran 51,391.

mod Main

trait Error { hint: String }

data SieveBroken composes Error {
  Count,
  Shape,
}

// --- The wheel's shape, computed once in spawn ------------------------------

// Mark the odd multiples of 3, 5, 7, 11, 13 in the 30,030-byte scratch
// `comp` (comp[r] = 1 ⟺ r shares a factor with 30,030; even r are never
// probed, so only odd multiples need marking — five exact-bound loops,
// m from p stepping 2p). The acquire zero-filled the region, so unmarked
// stays 0.
fn mark_composites(comp: Region) -> Unit {
  let mut a: Int = 3;
  while<5005> a < 30030 {
    Floor::store::<u8>(Floor::address_at(comp, a::u64), 1::u8);
    a with mut a + 6;
  }
  let mut b: Int = 5;
  while<3003> b < 30030 {
    Floor::store::<u8>(Floor::address_at(comp, b::u64), 1::u8);
    b with mut b + 10;
  }
  let mut c: Int = 7;
  while<2145> c < 30030 {
    Floor::store::<u8>(Floor::address_at(comp, c::u64), 1::u8);
    c with mut c + 14;
  }
  let mut d: Int = 11;
  while<1365> d < 30030 {
    Floor::store::<u8>(Floor::address_at(comp, d::u64), 1::u8);
    d with mut d + 22;
  }
  let mut e: Int = 13;
  while<1155> e < 30030 {
    Floor::store::<u8>(Floor::address_at(comp, e::u64), 1::u8);
    e with mut e + 26;
  }
}

// Collect the wheel's 5,760 half-gaps into `steps`: walk the odd r of
// [3, 30,029] (15,014 exact iterations), and at each RESIDENT (comp[r] = 0)
// record half the distance from the previous resident and advance — the
// same branchless keep/overwrite trick as the formatter's `put_glyph`
// (a non-resident stores a soon-overwritten byte at the same slot and
// advances nothing; `prev` moves by (r - prev)·keep). The walk finds the
// 5,759 residents after 1, so it fills steps[0..5758]; the last slot is the
// wrap gap 30,029 → 30,031 (≡ 1 of the next block), half-gap 1. Returns the
// number of gaps recorded — the caller demands exactly 5,760.
fn fill_steps(comp: Region, steps: Region) -> Int {
  let mut prev: Int = 1;
  let mut idx: Int = 0;
  let mut r: Int = 3;
  while<15014> r < 30031 {
    let c8 = Floor::load::<u8>(Floor::address_at(comp, r::u64));
    let cw = c8::u64;
    let ci = cw::Int;
    let keep = 1 - ci;
    let hg = Floor::sshr::<Int>(r - prev, 1);
    Floor::store::<u8>(Floor::address_at(steps, idx::u64), hg::u8);
    idx with mut idx + keep;
    prev with mut prev + (r - prev) * keep;
    r with mut r + 2;
  }
  Floor::store::<u8>(Floor::address_at(steps, idx::u64), 1::u8);
  idx + 1
}

// Duplicate the 5,760 half-gaps into the table's upper half (11,520 bytes
// total) so a strike walk NEVER wraps: the longest walk is f = 17's exact
// 11,283 strikes from wheel index 1, so its last step read is index 11,283
// — inside the doubled table — and every later factor starts at a higher
// index (at most 189) but strikes far fewer. Buying the wrap out of the hot
// loop with 5,760 setup bytes keeps the step-load address a plain increment
// — no select in the strike chain.
fn double_steps(steps: Region) -> Unit {
  let mut t: Int = 0;
  while<5760> t < 5760 {
    let s8 = Floor::load::<u8>(Floor::address_at(steps, t::u64));
    let u = t + 5760;
    Floor::store::<u8>(Floor::address_at(steps, u::u64), s8);
    t with mut t + 1;
  }
}

// Fill the TURN-STRIDE table `s4`: s4[j] = steps[j] + … + steps[j+3], the
// half-gap sum of one 4-strike turn starting at wheel index j (6 ≤ sum ≤ 20
// — measured over the wheel — so one u8). Computed as a sliding window over
// the doubled steps table (add the entering step, drop the leaving one),
// 11,516 slots — every index the walk can touch (≤ ~11,476 + the epilogue's
// few) plus slack, and the window's far read steps[j + 4] stays inside the
// doubled table's 11,520 bytes. FOUR chains, not eight, on purpose: the
// turn body must keep its cursors, bases, factor, limit and phase in
// REGISTERS, and the eight-chain body spills on x86-64 (measured — the
// spill reloads ate the interleave's gain); four chains fit.
fn fill_s4(steps: Region, s4: Region) -> Unit {
  let mut acc: Int = 0;
  let mut t: Int = 0;
  while<4> t < 4 {
    let x8 = Floor::load::<u8>(Floor::address_at(steps, t::u64));
    let xw = x8::u64;
    let xi = xw::Int;
    acc with mut acc + xi;
    t with mut t + 1;
  }
  let mut j: Int = 0;
  while<11516> j < 11516 {
    Floor::store::<u8>(Floor::address_at(s4, j::u64), acc::u8);
    let lo8 = Floor::load::<u8>(Floor::address_at(steps, j::u64));
    let low = lo8::u64;
    let loi = low::Int;
    let jh = j + 4;
    let hi8 = Floor::load::<u8>(Floor::address_at(steps, jh::u64));
    let hiw = hi8::u64;
    let hii = hiw::Int;
    acc with mut (acc + hii) - loi;
    j with mut j + 1;
  }
}

// Count the residents among the odd r of [1, 9,009] (4,505 exact
// iterations) — the tail block of the resident total R = 33·5,760 + tail,
// since 999,999 = 33·30,030 + 9,009. Branchless: a resident adds 1 - comp[r].
fn count_tail(comp: Region) -> Int {
  let mut cnt: Int = 0;
  let mut r: Int = 1;
  while<4505> r < 9010 {
    let c8 = Floor::load::<u8>(Floor::address_at(comp, r::u64));
    let cw = c8::u64;
    let ci = cw::Int;
    cnt with mut (cnt + 1) - ci;
    r with mut r + 2;
  }
  cnt
}

// The setup validator (crash-or-clean, same stance as `want_count`): a steps
// table that did not come out to exactly 5,760 gaps is a broken wheel and
// the race must not start.
fn want_wheel(n: Int) -> Int effect Panic {
  match n == 5760 {
    true  -> 0
    false -> Panic::raise(SieveBroken::Shape, "the wheel-30030 steps table must hold exactly phi(30030) = 5,760 half-gaps — the setup walk disagreed, so the sieve's shape is broken and no race can be scored")
  }
}

// --- The sieve (the garage pass, wheel-30030, cursors `let mut`) ------------

// Strike every wheel-resident multiple f·m (m resident, m >= f — the first
// strike is f·f) of the sieving factor `f`, whose wheel index is `fi`.
// `sel` is the caller's primality probe of f's own bit as 0/1; it scales
// the bit limit, so a composite f (sel = 0) pays the setup and then the
// walk condition is false from the start.
//
// The cursor is the BIT INDEX i = (f·m) >> 1 (f·m is odd). Advancing m by
// the wheel gap 2·steps[j] advances i by exactly f·steps[j], so a SERIAL
// walk is one carried chain — and the OOO core sits idle. Instead the walk
// runs v1's winning shape at the width the register file affords: FOUR
// INTERLEAVED CHAINS, chain k striking every 4th resident multiple (eight
// spills — measured, see `fill_s4`). Setup (once per factor) builds the 4
// ascending cursors c0 < c1 < c2 < c3 by three serial mul-adds over the
// steps table; one TURN then strikes all 4 (independent byte RMWs — v4's
// probe idiom: byte i >> 3, mask ishl(1, i) with the truncating `::u8`
// cast and the leaf's own mod-8 masking standing in for `& 7`) and
// advances each by its own turn stride f·s4[j+k] — 4 independent u8 loads,
// multiplies, adds. c3 is the turn's largest cursor, so `c3 < limit`
// proves the whole turn in range; the tables are doubled so j (= chain 0's
// phase, advancing 4 per turn) never wraps.
//
// Epilogue: when c3 crosses, the un-struck remainder of ALL chains is
// exactly the serial resident walk resumed from (c0, j) — at most 10
// strikes, since limit - c0 ≤ f · (the widest 3-step window, 17 half-gaps)
// and 10 consecutive residents always span more than 17.
//
// `sel` is the caller's primality probe as 0/1 scaling the limit: a
// composite f pays the setup and strikes nothing, arithmetic not branch.
// The 2,822 bound is f = 17's exact 11,283 strikes at 4 per turn.
// The strike epilogue, split out so the TURN loop's live set drops by one
// region: `steps` is only read here and in the setup, and keeping it out of
// `strike_5760` frees a register the turn body was spilling (measured — the
// spill reloads were the remaining toll). One cold call per factor.
fn drain_5760(flags: Region, steps: Region, f: Int, c0s: Int, js: Int, limit: Int) -> Int {
  let mut c0: Int = c0s;
  let mut j: Int = js;
  while<10> c0 < limit {
    let be = Floor::sshr::<Int>(c0, 3);
    let ke = Floor::ishl::<u8>(1::u8, c0::u8);
    let he = Floor::address_at(flags, be::u64);
    Floor::store::<u8>(he, Floor::bor::<u8>(Floor::load::<u8>(he), ke));
    let se = Floor::load::<u8>(Floor::address_at(steps, j::u64));
    let sew = se::u64;
    let sei = sew::Int;
    c0 with mut c0 + f * sei;
    j with mut j + 1;
  }
  0
}

fn strike_5760(flags: Region, steps: Region, s4: Region, f: Int, fi: Int, sel: Int) -> Int {
  let limit = 500000 * sel;
  let c0s = Floor::sshr::<Int>(f * f, 1);
  let p0 = Floor::load::<u8>(Floor::address_at(steps, fi::u64));
  let p0w = p0::u64;
  let p0i = p0w::Int;
  let c1s = c0s + f * p0i;
  let o1 = fi + 1;
  let p1 = Floor::load::<u8>(Floor::address_at(steps, o1::u64));
  let p1w = p1::u64;
  let p1i = p1w::Int;
  let c2s = c1s + f * p1i;
  let o2 = fi + 2;
  let p2 = Floor::load::<u8>(Floor::address_at(steps, o2::u64));
  let p2w = p2::u64;
  let p2i = p2w::Int;
  let c3s = c2s + f * p2i;
  let mut c0: Int = c0s;
  let mut c1: Int = c1s;
  let mut c2: Int = c2s;
  let mut c3: Int = c3s;
  let mut j: Int = fi;
  while<2822> c3 < limit {
    let b0 = Floor::sshr::<Int>(c0, 3);
    let k0 = Floor::ishl::<u8>(1::u8, c0::u8);
    let h0 = Floor::address_at(flags, b0::u64);
    Floor::store::<u8>(h0, Floor::bor::<u8>(Floor::load::<u8>(h0), k0));
    let b1 = Floor::sshr::<Int>(c1, 3);
    let k1 = Floor::ishl::<u8>(1::u8, c1::u8);
    let h1 = Floor::address_at(flags, b1::u64);
    Floor::store::<u8>(h1, Floor::bor::<u8>(Floor::load::<u8>(h1), k1));
    let b2 = Floor::sshr::<Int>(c2, 3);
    let k2 = Floor::ishl::<u8>(1::u8, c2::u8);
    let h2 = Floor::address_at(flags, b2::u64);
    Floor::store::<u8>(h2, Floor::bor::<u8>(Floor::load::<u8>(h2), k2));
    let b3 = Floor::sshr::<Int>(c3, 3);
    let k3 = Floor::ishl::<u8>(1::u8, c3::u8);
    let h3 = Floor::address_at(flags, b3::u64);
    Floor::store::<u8>(h3, Floor::bor::<u8>(Floor::load::<u8>(h3), k3));
    let a0 = Floor::load::<u8>(Floor::address_at(s4, j::u64));
    let a0w = a0::u64;
    let a0i = a0w::Int;
    c0 with mut c0 + f * a0i;
    let j1 = j + 1;
    let a1 = Floor::load::<u8>(Floor::address_at(s4, j1::u64));
    let a1w = a1::u64;
    let a1i = a1w::Int;
    c1 with mut c1 + f * a1i;
    let j2 = j + 2;
    let a2 = Floor::load::<u8>(Floor::address_at(s4, j2::u64));
    let a2w = a2::u64;
    let a2i = a2w::Int;
    c2 with mut c2 + f * a2i;
    let j3 = j + 3;
    let a3 = Floor::load::<u8>(Floor::address_at(s4, j3::u64));
    let a3w = a3::u64;
    let a3i = a3w::Int;
    c3 with mut c3 + f * a3i;
    j with mut j + 4;
  }
  drain_5760(flags, steps, f, c0, j, limit)
}

// Reset the flag region to all-clear IN PLACE at WORD grain, v1's clear on
// the odd-bitmap's size: 7,816 words (62,528 bytes — the 62,500 live bytes
// plus 28 pad bytes so the walk is whole words with no tail), four
// independent stores per iteration, 1,954 exact quads.
fn clear(flags: Region) -> Unit {
  let mut w: Int = 0;
  while<1954> w < 62528 {
    let w1 = w + 8;
    let w2 = w + 16;
    let w3 = w + 24;
    Floor::store::<u64>(Floor::address_at(flags, w::u64), 0::u64);
    Floor::store::<u64>(Floor::address_at(flags, w1::u64), 0::u64);
    Floor::store::<u64>(Floor::address_at(flags, w2::u64), 0::u64);
    Floor::store::<u64>(Floor::address_at(flags, w3::u64), 0::u64);
    w with mut w + 32;
  }
}

// One full wheel pass over the RECYCLED flag region: clear in place, run
// the factor walk (resident f from 17 while f² <= 10^6 — 189 exact
// candidates 17..997; composite f is skipped by its own bit via `sel`),
// then the word-grain count walk. `f`/`fi`, the word cursor and the partial
// sums are `let mut` register cursors (the register law). `base` is the
// setup-counted R + 5; count formula: see the header — (R + 5) - set.
//
// The factor's own bit: f is odd, so its bit index is f >> 1, its byte
// (f >> 1) >> 3 = f >> 4, its mask ishl(1, (f >> 1) & 7). fi never wraps —
// 189 steps from index 1 stays far below 5,760 — so the advance is a plain
// increment.
fn run_pass(flags: Region, steps: Region, s4: Region, base: Int) -> Int {
  clear(flags);
  let mut f: Int = 17;
  let mut fi: Int = 1;
  while<189> f * f < 1000001 {
    let fq = Floor::sshr::<Int>(f, 4);
    let fb = Floor::band::<Int>(Floor::sshr::<Int>(f, 1), 7);
    let fmask = Floor::ishl::<u8>(1::u8, fb::u8);
    let fbyte = Floor::load::<u8>(Floor::address_at(flags, fq::u64));
    let fhit = Floor::band::<u8>(fbyte, fmask);
    let sel = match fhit == 0::u8 {
      true  -> 1
      false -> 0
    };
    let z = strike_5760(flags, steps, s4, f, fi, sel);
    let g8 = Floor::load::<u8>(Floor::address_at(steps, fi::u64));
    let gw = g8::u64;
    let gi = gw::Int;
    f with mut f + 2 * gi;
    fi with mut fi + 1;
  }
  // Count walk at WORD grain, v1's inline two-ladder walk on the odd
  // bitmap's 7,816 words = 3,908 even pairs; the pad words are always zero
  // and non-resident bits are never struck, so summing the whole region is
  // summing the struck resident composites.
  let mut set: Int = 0;
  let mut set2: Int = 0;
  let mut w: Int = 0;
  while<3908> w < 62528 {
    let x = Floor::load::<u64>(Floor::address_at(flags, w::u64));
    let w2 = w + 8;
    let y = Floor::load::<u64>(Floor::address_at(flags, w2::u64));
    let xpairs = x - Floor::band::<u64>(Floor::ushr::<u64>(x, 1::u64), 6148914691236517205::u64);
    let xnib = Floor::band::<u64>(xpairs, 3689348814741910323::u64) + Floor::band::<u64>(Floor::ushr::<u64>(xpairs, 2::u64), 3689348814741910323::u64);
    let xbytes = Floor::band::<u64>(xnib + Floor::ushr::<u64>(xnib, 4::u64), 1085102592571150095::u64);
    let xs1 = xbytes + Floor::ushr::<u64>(xbytes, 8::u64);
    let xs2 = xs1 + Floor::ushr::<u64>(xs1, 16::u64);
    let xs3 = xs2 + Floor::ushr::<u64>(xs2, 32::u64);
    let xc = Floor::band::<u64>(xs3, 127::u64);
    let ypairs = y - Floor::band::<u64>(Floor::ushr::<u64>(y, 1::u64), 6148914691236517205::u64);
    let ynib = Floor::band::<u64>(ypairs, 3689348814741910323::u64) + Floor::band::<u64>(Floor::ushr::<u64>(ypairs, 2::u64), 3689348814741910323::u64);
    let ybytes = Floor::band::<u64>(ynib + Floor::ushr::<u64>(ynib, 4::u64), 1085102592571150095::u64);
    let ys1 = ybytes + Floor::ushr::<u64>(ybytes, 8::u64);
    let ys2 = ys1 + Floor::ushr::<u64>(ys1, 16::u64);
    let ys3 = ys2 + Floor::ushr::<u64>(ys2, 32::u64);
    let yc = Floor::band::<u64>(ys3, 127::u64);
    set with mut set + xc::Int;
    set2 with mut set2 + yc::Int;
    w with mut w + 16;
  }
  base - (set + set2)
}

// The per-pass validator (crash-or-clean): a pass whose count is not exactly
// pi(10^6) is a broken sieve and must NOT post a score, so it raises.
fn want_count(count: Int) -> Int effect Panic {
  match count == 78498 {
    true  -> 0
    false -> Panic::raise(SieveBroken::Count, "a wheel-30030 pass counted a wrong number of primes under 1,000,000 — pi(10^6) is exactly 78,498; the drag-race result is invalid unless every pass agrees")
  }
}

// --- The decimal report: division-free, U8-free-at-the-boundary ------------
// (Byte-for-byte the bitwise app's — see v4's header for why the formatter
// keeps its `Region` cursors.)

// Fill the powers-of-ten table `pw` (Int words at byte offsets 0,8,..,96):
// pw[i*8] = 10^i for i in 0..12 (covers any value below 10^13 — passes are
// thousands, elapsed is ~5e9 ns). Explicit stores, not a computed loop: the
// literals ARE the table, greppable at a glance.
fn fill_powers(pw: Region) -> Unit {
  Floor::store::<Int>(Floor::address_at(pw, 0::u64), 1);
  Floor::store::<Int>(Floor::address_at(pw, 8::u64), 10);
  Floor::store::<Int>(Floor::address_at(pw, 16::u64), 100);
  Floor::store::<Int>(Floor::address_at(pw, 24::u64), 1000);
  Floor::store::<Int>(Floor::address_at(pw, 32::u64), 10000);
  Floor::store::<Int>(Floor::address_at(pw, 40::u64), 100000);
  Floor::store::<Int>(Floor::address_at(pw, 48::u64), 1000000);
  Floor::store::<Int>(Floor::address_at(pw, 56::u64), 10000000);
  Floor::store::<Int>(Floor::address_at(pw, 64::u64), 100000000);
  Floor::store::<Int>(Floor::address_at(pw, 72::u64), 1000000000);
  Floor::store::<Int>(Floor::address_at(pw, 80::u64), 10000000000);
  Floor::store::<Int>(Floor::address_at(pw, 88::u64), 100000000000);
  Floor::store::<Int>(Floor::address_at(pw, 96::u64), 1000000000000);
}

// Fill the glyph table `gl` (U8 bytes): gl[0..9] = '0'..'9' (ASCII 48..57),
// gl[10] = '.' (46). A glyph is copied byte-to-byte (load::<u8> -> store::<u8>,
// both inline) so no U8 value ever crosses a function boundary.
fn fill_glyphs(gl: Region) -> Unit {
  Floor::store::<u8>(Floor::address_at(gl, 0::u64), 48::u8);
  Floor::store::<u8>(Floor::address_at(gl, 1::u64), 49::u8);
  Floor::store::<u8>(Floor::address_at(gl, 2::u64), 50::u8);
  Floor::store::<u8>(Floor::address_at(gl, 3::u64), 51::u8);
  Floor::store::<u8>(Floor::address_at(gl, 4::u64), 52::u8);
  Floor::store::<u8>(Floor::address_at(gl, 5::u64), 53::u8);
  Floor::store::<u8>(Floor::address_at(gl, 6::u64), 54::u8);
  Floor::store::<u8>(Floor::address_at(gl, 7::u64), 55::u8);
  Floor::store::<u8>(Floor::address_at(gl, 8::u64), 56::u8);
  Floor::store::<u8>(Floor::address_at(gl, 9::u64), 57::u8);
  Floor::store::<u8>(Floor::address_at(gl, 10::u64), 46::u8);
}

// Extract the digit at place `pw[idx]` from the remaining value held in
// `work[0]`: subtract the place value up to nine times, decrementing the
// remainder IN PLACE and returning the count (0..9). Division-free — this
// three-line loop is what stands in for `/` and `%`.
fn digit_at(pw: Region, work: Region, idx: Int) -> Int {
  let place_off = idx * 8;
  let place = Floor::load::<Int>(Floor::address_at(pw, place_off::u64));
  Floor::store::<Int>(Floor::address_at(work, 32::u64), 0);
  while<9> Floor::load::<Int>(Floor::address_at(work, 0::u64)) >= place {
    let rem = Floor::load::<Int>(Floor::address_at(work, 0::u64));
    Floor::store::<Int>(Floor::address_at(work, 0::u64), rem - place);
    let d = Floor::load::<Int>(Floor::address_at(work, 32::u64));
    Floor::store::<Int>(Floor::address_at(work, 32::u64), d + 1);
  }
  Floor::load::<Int>(Floor::address_at(work, 32::u64))
}

// Write glyph `gl[slot]` into `buf` at the current length `work[8]`, then
// advance the length by `keep` (1 to keep the glyph, 0 to let the next write
// overwrite it — how leading zeros are suppressed without a branch).
fn put_glyph(buf: Region, gl: Region, work: Region, slot: Int, keep: Int) -> Unit {
  let len = Floor::load::<Int>(Floor::address_at(work, 8::u64));
  let ch = Floor::load::<u8>(Floor::address_at(gl, slot::u64));
  Floor::store::<u8>(Floor::address_at(buf, len::u64), ch);
  Floor::store::<Int>(Floor::address_at(work, 8::u64), len + keep);
}

// Render `n` as decimal into `buf`, returning the byte length. Walk places
// from 10^12 down to 10^0; suppress leading zeros (`started`) but always emit
// the units place (`idx == 0`) so zero renders as "0". work: [0] rem, [8]
// len, [16] started, [24] idx, [32] digit.
fn emit_int(buf: Region, pw: Region, gl: Region, work: Region, n: Int) -> Int {
  Floor::store::<Int>(Floor::address_at(work, 0::u64), n);
  Floor::store::<Int>(Floor::address_at(work, 8::u64), 0);
  Floor::store::<Int>(Floor::address_at(work, 16::u64), 0);
  Floor::store::<Int>(Floor::address_at(work, 24::u64), 12);
  while<13> Floor::load::<Int>(Floor::address_at(work, 24::u64)) >= 0 {
    let idx = Floor::load::<Int>(Floor::address_at(work, 24::u64));
    let digit = digit_at(pw, work, idx);
    let prev = Floor::load::<Int>(Floor::address_at(work, 16::u64));
    let started = match digit > 0 {
      true  -> 1
      false -> prev
    };
    Floor::store::<Int>(Floor::address_at(work, 16::u64), started);
    let last = match idx == 0 {
      true  -> 1
      false -> 0
    };
    let keep = match started == 1 {
      true  -> 1
      false -> last
    };
    put_glyph(buf, gl, work, digit, keep);
    Floor::store::<Int>(Floor::address_at(work, 24::u64), idx - 1);
  }
  Floor::load::<Int>(Floor::address_at(work, 8::u64))
}

// Render `ns` nanoseconds as decimal SECONDS ("S.fffffffff", nine fraction
// digits) into `buf`, returning the byte length. Walk places from 10^10 down
// to 10^0: idx >= 9 is the seconds part (leading zeros suppressed, but the
// units place `idx == 9` is forced so the seconds are never empty), idx <= 8
// is the nine-digit fraction (every digit kept), and a '.' (glyph slot 10) is
// written just before the first fraction digit (idx == 8).
fn emit_seconds(buf: Region, pw: Region, gl: Region, work: Region, ns: Int) -> Int {
  Floor::store::<Int>(Floor::address_at(work, 0::u64), ns);
  Floor::store::<Int>(Floor::address_at(work, 8::u64), 0);
  Floor::store::<Int>(Floor::address_at(work, 16::u64), 0);
  Floor::store::<Int>(Floor::address_at(work, 24::u64), 10);
  while<11> Floor::load::<Int>(Floor::address_at(work, 24::u64)) >= 0 {
    let idx = Floor::load::<Int>(Floor::address_at(work, 24::u64));
    let dot = match idx == 8 {
      true  -> 1
      false -> 0
    };
    put_glyph(buf, gl, work, 10, dot);
    let digit = digit_at(pw, work, idx);
    let prev = Floor::load::<Int>(Floor::address_at(work, 16::u64));
    let started = match digit > 0 {
      true  -> 1
      false -> prev
    };
    Floor::store::<Int>(Floor::address_at(work, 16::u64), started);
    let force = match idx == 9 {
      true  -> 1
      false -> 0
    };
    let frac = match idx <= 8 {
      true  -> 1
      false -> 0
    };
    let s_or_force = match started == 1 {
      true  -> 1
      false -> force
    };
    let keep = match s_or_force == 1 {
      true  -> 1
      false -> frac
    };
    put_glyph(buf, gl, work, digit, keep);
    Floor::store::<Int>(Floor::address_at(work, 24::u64), idx - 1);
  }
  Floor::load::<Int>(Floor::address_at(work, 8::u64))
}

// --- The actor: race for five seconds, then report -------------------------

actor Main {
  fn spawn() -> Unit {
    let pw = Alloc::os_acquire(128::usize);
    let gl = Alloc::os_acquire(16::usize);
    let work = Alloc::os_acquire(128::usize);
    let out = Alloc::os_acquire(64::usize);
    // The flag region (odd bitmap, 7,816 words) and the steps table:
    // acquired ONCE — flags recycled every pass by `clear`, the table
    // immutable after setup. The 30,030-byte scratch is setup-only and is
    // released before the race (last acquired, first released).
    let flags = Alloc::os_acquire(62528::usize);
    let steps = Alloc::os_acquire(11520::usize);
    let s4 = Alloc::os_acquire(11520::usize);
    let comp = Alloc::os_acquire(30032::usize);
    fill_powers(pw);
    fill_glyphs(gl);
    mark_composites(comp);
    let nsteps = fill_steps(comp, steps);
    let shape = want_wheel(nsteps);
    double_steps(steps);
    fill_s4(steps, s4);
    // R = 33 full blocks + the 9,009-residue tail, counted from the scratch;
    // the count formula's base is R + 5 (see the header).
    let tail = count_tail(comp);
    let base = (190080 + tail) + 5;
    Alloc::os_release(comp);
    let mut passes: Int = 0;
    let start = Time::now();
    let deadline = start + 5000000000;
    // Race: one verified wheel pass per iteration until the deadline passes.
    // The 200,000 bound is a safety ceiling (a pass's ~149k strikes cannot
    // run under 25 us, so 5 s cannot reach it) — the loop exits on the
    // clock, never the bound.
    while<200000> Time::now() < deadline {
      let count = run_pass(flags, steps, s4, base);
      let g = want_count(count);
      passes with mut passes + 1;
    }
    let elapsed = Time::now() - start;
    Alloc::os_release(s4);
    Alloc::os_release(steps);
    Alloc::os_release(flags);
    // Emit the drag-race line: literals via Floor::write_bytes over the
    // String ABI words, the two rendered numbers via the digit Region.
    let out_len = Bytes::str_len("cklang;"::String);
    Floor::write_bytes(1::i64, Bytes::of_str("cklang;"::String), out_len::i64);
    let n1 = emit_int(out, pw, gl, work, passes);
    Floor::write_bytes(1::i64, out, n1::i64);
    let out_len1 = Bytes::str_len(";"::String);
    Floor::write_bytes(1::i64, Bytes::of_str(";"::String), out_len1::i64);
    let n2 = emit_seconds(out, pw, gl, work, elapsed);
    Floor::write_bytes(1::i64, out, n2::i64);
    let out_len2 = Bytes::str_len(";1;algorithm=wheel,faithful=yes,bits=1\n"::String);
    Floor::write_bytes(1::i64, Bytes::of_str(";1;algorithm=wheel,faithful=yes,bits=1\n"::String), out_len2::i64);
    Alloc::os_release(out);
    Alloc::os_release(work);
    Alloc::os_release(gl);
    Alloc::os_release(pw);
  }

  test {}
}
