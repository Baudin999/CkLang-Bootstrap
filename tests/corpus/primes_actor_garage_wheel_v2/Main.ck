// primes_actor_garage_wheel_v2 — the SAME wheel-30 race as
// `corpus/primes_actor_garage_wheel_v1`, re-expressed through the language's
// own abstraction surface. v1 proved the wheel CLASS by writing the "assembly
// style" by hand: every magic divide spelled out (24 textual copies of
// `sshr(n * 2290649225, 36)`), every strike class a hand-flattened block of
// scalars (q0..q7, r0..r7, k0..k7, l0..l7), the SWAR ladder inlined twice.
// v2 asks the follow-up question: can the SAME machine walk be written with
// records, helper fns, and a sum type — the features the language already
// has — without changing what runs?
//
//   * the magic /30 lives in ONE fn (`wheel_byte`); the byte/residue split is
//     ONE record-returning fn (`slot_of` -> `Slot { byte, residue }`) —
//     records cross fn boundaries BY VALUE as their flattened word sequence
//     (the `record_fn_cross` law), so a Slot is two return words, no pointer;
//   * a strike class is a RECORD (`Strike { cursor, limit, mask }`) that
//     crosses into the epilogue (`drain`) BY VALUE as a param — v1's 8
//     hand-unrolled 21-line setup blocks become 8 four-line slot/mask/limit
//     groups over the helpers. (The record stays on the PARAM side of the
//     ABI: a 3-word record RETURN overflows Cranelift's 2-register
//     multi-value budget — discovered by this entry, honest limit, so
//     `slot_of` returns the 2-word `Slot` and `Strike` is built locally);
//   * the primality probe answers in a SUM TYPE (`Candidacy::Live/Struck`,
//     one tag word — the `match_variant` law), matched to the arithmetic
//     `sel` the walk actually consumes; the sel-scaled-limit trick itself is
//     unchanged (a composite f pays setup and strikes nothing);
//   * the strike RMW is ONE fn (`strike_byte`) for the cold paths, the
//     per-class epilogue ONE fn (`drain`), the count walk calls `pop_bits`
//     instead of inlining the ladder twice.
//
// The ALGORITHM is byte-for-byte v1's: same wheel table (`fill_wheel`,
// unchanged), same flag layout (one bit per residue of {1,7,11,13,17,19,23,29}
// mod 30, 33,344 bytes = 4,168 whole words), same magic constant, same
// per-turn walk (8 independent byte RMWs + 8 register adds — the cursors stay
// `let mut` register scalars through the hot loop; the records are unpacked
// once, before it), same exact bounds (4,761 turns, while<1> epilogues), same
// count formula (266,668 - set), same per-pass 78,498 validator, same
// recycled-region chassis. What changed is WHO holds the repetition: the
// compiler's call/record lowering instead of the source text.
//
// The honest cost, MEASURED: v0 does NOT inline user fns, so every helper
// call is a real Cranelift call. With `strike_byte` in the HOT loop too
// (~320k strikes/pass each paying call overhead), the toll was ×0.26 of v1
// (13,695 / 13,923 passes vs 51,295 / 54,021, same-machine interleaved 5 s
// races, 2026-07-18) — an inliner-shaped hole, not a class change. So the
// hot loop is the ONE deliberate break-the-glass: its 8 RMWs stay inline
// (v1's exact quad), while every ONCE-PER-PRIME or ONCE-PER-WORD path keeps
// its helper — setup (~40 calls/prime), epilogue (`drain`), probe, count
// walk (`pop_bits`, 4,168 calls/pass) — ~20k cold calls/pass against ~320k
// hot strikes. That split is the review's own bargain: abstraction where
// the machine can afford it today, glass broken where it cannot, and the
// v1-vs-v2 gap on the same table is the standing measure of what an
// inliner would buy back. Same class tag (`algorithm=wheel`) — the
// algorithm is identical; only the expression differs.
//
// Measured (2026-07-18, same-machine interleaved 5 s races, `--opt speed`,
// every pass 78,498-validated): this final shape 46,830 / 45,614 passes vs
// v1's 52,425 / 53,413 on the same runs — ×0.87, the ~12% toll of the ~20k
// cold helper calls per pass. The all-helpers experiment (strike_byte in
// the hot loop too) measured ×0.26 (13,695 / 13,923 vs 51,295 / 54,021)
// before the glass was re-broken.
//
// Everything below the sieve — the division-free decimal report, the actor
// race shell — is byte-for-byte v1's (see its header and v4's for the
// chassis story).

mod Main

trait Error { hint: String }

data SieveBroken composes Error {
  Count,
}

// The primality probe's answer, one tag word: `Live` = f's own bit is still
// clear (f is prime — every composite below f² was struck by a smaller
// factor), `Struck` = f is composite and its walk must strike nothing.
data Candidacy {
  Live,
  Struck,
}

// A candidate's home in the flag region: byte index (n/30) and residue
// (n mod 30). The residue is CONSTANT along a strike class's whole walk
// (a wheel turn adds 30f: byte += f, residue fixed) — that constancy is
// what makes `Strike` below possible.
record Slot {
  byte:    Int,
  residue: Int,
}

// One strike class as a single value: the walking byte cursor, its exclusive
// byte limit (pre-scaled by `sel`, so a composite f's walk is all-false),
// and the residue's bit mask (as the Int the tables fn widened; `strike_byte`
// narrows it back to the u8 the RMW needs). Built locally per class and
// handed to `drain` BY VALUE (three flattened param words) — a 3-word record
// fits the param registers but NOT the 2-register multi-value return, so no
// fn returns one.
record Strike {
  cursor: Int,
  limit:  Int,
  mask:   Int,
}

// --- The wheel arithmetic, named once -------------------------------------

// n/30 as one multiply and one shift — the magic-constant division
// n/30 = (n * 2290649225) >> 36, exact for every n below 2^36/14 (≈ 4.9e9;
// our n stay under ~1.03e6). No division leaf is touched, none is asked for.
fn wheel_byte(n: Int) -> Int {
  Floor::sshr::<Int>(n * 2290649225, 36)
}

// Split n into its flag-region home: byte n/30 (magic divide) and residue
// n - 30*(n/30). Returned by value as two words (the record fn-cross law).
fn slot_of(n: Int) -> Slot {
  let q = wheel_byte(n);
  let r = n - q * 30;
  Slot { byte: q, residue: r }
}

// Gap table read (`tabs[0..7]`): wheel index -> distance to the next
// resident residue, widened to the Int the cursor arithmetic runs on.
fn gap_after(tabs: Region, at: Int) -> Int {
  let g = Floor::load::<u8>(Floor::address_at(tabs, at::u64));
  g::Int
}

// The wheel-index successor: 8 residue classes, round-robin.
fn next_slot(at: Int) -> Int {
  Floor::band::<Int>(at + 1, 7)
}

// Mask table read (`tabs[8..37]`): residue -> its bit (0 for non-residents),
// widened to Int for the `Strike` record.
fn mask_of(tabs: Region, residue: Int) -> Int {
  let off = 8 + residue;
  let m = Floor::load::<u8>(Floor::address_at(tabs, off::u64));
  m::Int
}

// A class's exact byte limit: l = (999,999 - r)/30 + 1 — byte c holds
// candidate 30c + r, so c < l is exactly n <= 999,999 — scaled by `sel` so a
// composite f's every walk condition is false; the skip is arithmetic,
// exactly v1's.
fn limit_of(residue: Int, sel: Int) -> Int {
  let d = 999999 - residue;
  (wheel_byte(d) + 1) * sel
}

// The strike RMW, named once for the COLD paths: flags[at] |= mask. The
// epilogue's at-most-one strike per class calls this; the hot loop keeps
// the quad inline (the measured break-the-glass — see the header).
fn strike_byte(flags: Region, at: Int, mask: Int) -> Unit {
  let h = Floor::address_at(flags, at::u64);
  let m = mask::u8;
  Floor::store::<u8>(h, Floor::bor::<u8>(Floor::load::<u8>(h), m));
}

// One class's epilogue, taking the class AS ONE VALUE (the `Strike` record
// crosses by value as its three flattened param words): after the turn loop
// each class has AT MOST ONE strike left (m_7 - m_0 <= 28, so the next turn
// overshoots by > 2f), hence the exact while<1> bound.
fn drain(flags: Region, s: Strike, f: Int) -> Unit {
  let limit = s.limit;
  let mask = s.mask;
  let mut c: Int = s.cursor;
  while<1> c < limit {
    strike_byte(flags, c, mask);
    c with mut c + f;
  }
}

// --- The sieve (the garage pass, wheel-30, cursors `let mut`) ---------------

// Strike every wheel-resident multiple f·m (m wheel-resident, m >= f — the
// first strike is f·f) of the sieving factor `f`, whose wheel index is `fi`.
// `sel` (1 = prime, 0 = composite) scales every class limit in
// `strike_class`.
//
// Setup (once per prime): the first wheel turn's 8 multipliers via the gap
// table (m_0 = f), then one slot/mask/limit group per multiplier over the
// named helpers — v1's eight 21-line scalar blocks. The cursors stay
// `let mut` register scalars through the hot loop (the register law), the
// masks/limits loop-invariant locals; the `Strike` records are assembled
// for the epilogue, where each class crosses into `drain` as one value.
//
// Hot loop (one wheel turn): 8 independent byte RMWs, 8 register adds of f
// — INLINE, v1's exact quad (the measured break-the-glass; the masks are
// narrowed to their u8 once, before the loop). m_7 is the turn's largest
// multiplier, so `c7 < l7` proves the whole turn is in range. The 4,761
// bound is f = 7's exact turn count:
// n_7 = 7·(31 + 30t) <= 999,999 -> t <= 4,760.
fn strike_wheel(flags: Region, tabs: Region, f: Int, fi: Int, sel: Int) -> Unit {
  let m1 = f + gap_after(tabs, fi);
  let i1 = next_slot(fi);
  let m2 = m1 + gap_after(tabs, i1);
  let i2 = next_slot(i1);
  let m3 = m2 + gap_after(tabs, i2);
  let i3 = next_slot(i2);
  let m4 = m3 + gap_after(tabs, i3);
  let i4 = next_slot(i3);
  let m5 = m4 + gap_after(tabs, i4);
  let i5 = next_slot(i4);
  let m6 = m5 + gap_after(tabs, i5);
  let i6 = next_slot(i5);
  let m7 = m6 + gap_after(tabs, i6);
  let s0 = slot_of(f * f);
  let k0 = mask_of(tabs, s0.residue);
  let l0 = limit_of(s0.residue, sel);
  let mut c0: Int = s0.byte;
  let s1 = slot_of(f * m1);
  let k1 = mask_of(tabs, s1.residue);
  let l1 = limit_of(s1.residue, sel);
  let mut c1: Int = s1.byte;
  let s2 = slot_of(f * m2);
  let k2 = mask_of(tabs, s2.residue);
  let l2 = limit_of(s2.residue, sel);
  let mut c2: Int = s2.byte;
  let s3 = slot_of(f * m3);
  let k3 = mask_of(tabs, s3.residue);
  let l3 = limit_of(s3.residue, sel);
  let mut c3: Int = s3.byte;
  let s4 = slot_of(f * m4);
  let k4 = mask_of(tabs, s4.residue);
  let l4 = limit_of(s4.residue, sel);
  let mut c4: Int = s4.byte;
  let s5 = slot_of(f * m5);
  let k5 = mask_of(tabs, s5.residue);
  let l5 = limit_of(s5.residue, sel);
  let mut c5: Int = s5.byte;
  let s6 = slot_of(f * m6);
  let k6 = mask_of(tabs, s6.residue);
  let l6 = limit_of(s6.residue, sel);
  let mut c6: Int = s6.byte;
  let s7 = slot_of(f * m7);
  let k7 = mask_of(tabs, s7.residue);
  let l7 = limit_of(s7.residue, sel);
  let mut c7: Int = s7.byte;
  let kb0 = k0::u8;
  let kb1 = k1::u8;
  let kb2 = k2::u8;
  let kb3 = k3::u8;
  let kb4 = k4::u8;
  let kb5 = k5::u8;
  let kb6 = k6::u8;
  let kb7 = k7::u8;
  while<4761> c7 < l7 {
    let h0 = Floor::address_at(flags, c0::u64);
    Floor::store::<u8>(h0, Floor::bor::<u8>(Floor::load::<u8>(h0), kb0));
    let h1 = Floor::address_at(flags, c1::u64);
    Floor::store::<u8>(h1, Floor::bor::<u8>(Floor::load::<u8>(h1), kb1));
    let h2 = Floor::address_at(flags, c2::u64);
    Floor::store::<u8>(h2, Floor::bor::<u8>(Floor::load::<u8>(h2), kb2));
    let h3 = Floor::address_at(flags, c3::u64);
    Floor::store::<u8>(h3, Floor::bor::<u8>(Floor::load::<u8>(h3), kb3));
    let h4 = Floor::address_at(flags, c4::u64);
    Floor::store::<u8>(h4, Floor::bor::<u8>(Floor::load::<u8>(h4), kb4));
    let h5 = Floor::address_at(flags, c5::u64);
    Floor::store::<u8>(h5, Floor::bor::<u8>(Floor::load::<u8>(h5), kb5));
    let h6 = Floor::address_at(flags, c6::u64);
    Floor::store::<u8>(h6, Floor::bor::<u8>(Floor::load::<u8>(h6), kb6));
    let h7 = Floor::address_at(flags, c7::u64);
    Floor::store::<u8>(h7, Floor::bor::<u8>(Floor::load::<u8>(h7), kb7));
    c0 with mut c0 + f;
    c1 with mut c1 + f;
    c2 with mut c2 + f;
    c3 with mut c3 + f;
    c4 with mut c4 + f;
    c5 with mut c5 + f;
    c6 with mut c6 + f;
    c7 with mut c7 + f;
  }
  let e0 = Strike { cursor: c0, limit: l0, mask: k0 };
  drain(flags, e0, f);
  let e1 = Strike { cursor: c1, limit: l1, mask: k1 };
  drain(flags, e1, f);
  let e2 = Strike { cursor: c2, limit: l2, mask: k2 };
  drain(flags, e2, f);
  let e3 = Strike { cursor: c3, limit: l3, mask: k3 };
  drain(flags, e3, f);
  let e4 = Strike { cursor: c4, limit: l4, mask: k4 };
  drain(flags, e4, f);
  let e5 = Strike { cursor: c5, limit: l5, mask: k5 };
  drain(flags, e5, f);
  let e6 = Strike { cursor: c6, limit: l6, mask: k6 };
  drain(flags, e6, f);
  let e7 = Strike { cursor: c7, limit: l7, mask: k7 };
  drain(flags, e7, f);
}

// Count the set bits of one 64-bit flag word — the textbook SWAR
// Hamming-weight ladder, byte-for-byte v4's (see that header for the
// overflow-free arithmetic). v1 inlined this ladder twice in the count
// walk; v2's walk CALLS it — that call is part of what this entry measures.
fn pop_bits(x: u64) -> Int {
  let pairs = x - Floor::band::<u64>(Floor::ushr::<u64>(x, 1::u64), 6148914691236517205::u64);
  let nib_lo = Floor::band::<u64>(pairs, 3689348814741910323::u64);
  let nib_hi = Floor::band::<u64>(Floor::ushr::<u64>(pairs, 2::u64), 3689348814741910323::u64);
  let nibbles = nib_lo + nib_hi;
  let bytes = Floor::band::<u64>(nibbles + Floor::ushr::<u64>(nibbles, 4::u64), 1085102592571150095::u64);
  let s1 = bytes + Floor::ushr::<u64>(bytes, 8::u64);
  let s2 = s1 + Floor::ushr::<u64>(s1, 16::u64);
  let s3 = s2 + Floor::ushr::<u64>(s2, 32::u64);
  let n = Floor::band::<u64>(s3, 127::u64);
  n::Int
}

// Reset the flag region to all-clear IN PLACE at WORD grain, v1's clear
// unchanged: 4,168 words (33,344 bytes — the 33,334 live bytes plus 10 pad
// bytes so the walk is whole words with no tail), four independent stores
// per iteration, 1,042 exact quads.
fn clear(flags: Region) -> Unit {
  let mut w: Int = 0;
  while<1042> w < 33344 {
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

// Probe candidate f's own bit: clear = `Live` (f is prime), set = `Struck`.
// The answer is a one-word tag (the bare-variant law), matched by the caller
// into the arithmetic `sel` the walk consumes.
fn probe(flags: Region, tabs: Region, f: Int) -> Candidacy {
  let s = slot_of(f);
  let r = s.residue;
  let q = s.byte;
  let k = mask_of(tabs, r);
  let b = Floor::load::<u8>(Floor::address_at(flags, q::u64));
  let kb = k::u8;
  let hit = Floor::band::<u8>(b, kb);
  match hit == 0::u8 {
    true  -> Candidacy::Live
    false -> Candidacy::Struck
  }
}

// One full wheel pass over the RECYCLED flag region: clear in place, run
// the factor walk (wheel-resident f from 7 while f² <= 10^6 — 265 exact
// candidates 7..997; composite f is skipped by its own bit, so only primes
// pay a strike setup), then the word-grain count walk (two `pop_bits` words
// per iteration, two independent partial sums — v1's shape, the ladder now
// a call). Count formula: see the header — 266,668 - set.
fn run_pass(flags: Region, tabs: Region) -> Int {
  clear(flags);
  let mut f: Int = 7;
  let mut fi: Int = 1;
  while<265> f * f < 1000001 {
    let liveness = probe(flags, tabs, f);
    let sel = match liveness {
      Candidacy::Live   -> 1
      Candidacy::Struck -> 0
    };
    strike_wheel(flags, tabs, f, fi, sel);
    let step = gap_after(tabs, fi);
    f with mut f + step;
    fi with mut Floor::band::<Int>(fi + 1, 7);
  }
  let mut set: Int = 0;
  let mut set2: Int = 0;
  let mut w: Int = 0;
  while<2084> w < 33344 {
    let x = Floor::load::<u64>(Floor::address_at(flags, w::u64));
    let w2 = w + 8;
    let y = Floor::load::<u64>(Floor::address_at(flags, w2::u64));
    let xc = pop_bits(x);
    let yc = pop_bits(y);
    set with mut set + xc;
    set2 with mut set2 + yc;
    w with mut w + 16;
  }
  let count = 266668 - (set + set2);
  count
}

// The per-pass validator (crash-or-clean): a pass whose count is not exactly
// pi(10^6) is a broken sieve and must NOT post a score, so it raises.
fn want_count(count: Int) -> Int effect Panic {
  match count == 78498 {
    true  -> 0
    false -> Panic::raise(SieveBroken::Count, "a wheel pass counted a wrong number of primes under 1,000,000 — pi(10^6) is exactly 78,498; the drag-race result is invalid unless every pass agrees")
  }
}

// Fill the wheel table `tabs` (u8 bytes, 64-byte region, filled once — the
// wheel's shape as DATA), byte-for-byte v1's:
//   [0..7]  gap by wheel index: W = [1,7,11,13,17,19,23,29], gap[i] =
//           W[i+1] - W[i] (wrapping: 29 -> 31 is 2), so a `let mut`
//           residue cursor advances resident-to-resident with one load.
//   [8..37] mask by residue: 8 + r holds bit(idx(r)) for the 8 residents;
//           every other byte stays the 0 the acquire zero-filled (this
//           region is never cleared), so a non-resident probe reads 0.
fn fill_wheel(tabs: Region) -> Unit {
  Floor::store::<u8>(Floor::address_at(tabs, 0::u64), 6::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 1::u64), 4::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 2::u64), 2::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 3::u64), 4::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 4::u64), 2::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 5::u64), 4::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 6::u64), 6::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 7::u64), 2::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 9::u64), 1::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 15::u64), 2::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 19::u64), 4::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 21::u64), 8::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 25::u64), 16::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 27::u64), 32::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 31::u64), 64::u8);
  Floor::store::<u8>(Floor::address_at(tabs, 37::u64), 128::u8);
}

// --- The decimal report: division-free, U8-free-at-the-boundary ------------
// (Byte-for-byte the wheel_v1 app's — see v4's header for why the formatter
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
    // The flag region (wheel-30, 4,168 words) and the wheel table: acquired
    // ONCE — flags recycled every pass by `clear`, the table immutable.
    let flags = Alloc::os_acquire(33344::usize);
    let tabs = Alloc::os_acquire(64::usize);
    fill_powers(pw);
    fill_glyphs(gl);
    fill_wheel(tabs);
    let mut passes: Int = 0;
    let start = Time::now();
    let deadline = start + 5000000000;
    // Race: one verified wheel pass per iteration until the deadline passes.
    // The 200,000 bound is a safety ceiling (a pass's ~320k strikes cannot
    // run under 25 us, so 5 s cannot reach it) — the loop exits on the
    // clock, never the bound.
    while<200000> Time::now() < deadline {
      let count = run_pass(flags, tabs);
      let g = want_count(count);
      passes with mut passes + 1;
    }
    let elapsed = Time::now() - start;
    Alloc::os_release(tabs);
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
