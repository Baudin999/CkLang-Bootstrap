// primes_actor_garage_wheel_v1 — the WHEEL-30 sibling of
// `corpus/primes_actor_garage_bitwise_v4` (the recycled-region app; see its
// header for the chassis story and v2's for the drag-race rules). The wheel
// bakes the primes 2, 3, 5 into the FLAG LAYOUT: only the 8 residues
// {1,7,11,13,17,19,23,29} mod 30 own a bit — candidate n = 30·block + r owns
// bit `idx(r)` of byte `block` — so the region shrinks from 62,500 to 33,334
// live bytes (266,666 candidate bits below 1,000,000, one byte per 30
// numbers; allocated as 33,344 = 4,168 whole words so the clear and count
// walks need no tail — the 10 pad bytes are cleared, never struck, and count
// zero). A DIFFERENT CLASS, tagged honestly: `algorithm=wheel`, not base —
// the pass count shares v4's table but not its row.
//
// Everything the wheel needs is pure CkLang over leaves the floor already
// has:
//
//   * /30 and %30 are ONE multiply and one shift — the magic-constant
//     division n/30 = (n * 2290649225) >> 36, exact for every n below
//     2^36/14 (≈ 4.9e9; our n stay under ~1.03e6). No division leaf is
//     touched, none is asked for.
//   * the wheel's SHAPE lives in a 64-byte table Region filled once in
//     `spawn` (`fill_wheel`): 8 gap bytes (wheel index -> distance to the
//     next residue) and 30 mask bytes (residue -> its bit, 0 for
//     non-residents). Data in a Region, not mechanism in the compiler.
//   * a sieving prime's strike walk is the 8 residue classes of its
//     multiplier UNROLLED: m runs over wheel residents from f, and one
//     wheel turn (m += 30) moves all 8 strike bytes by EXACTLY f (n += 30f
//     is byte += f, residue fixed), so after a once-per-prime setup (8
//     magic-divides for the 8 start bytes/masks/limits) the hot loop is 8
//     independent byte RMWs and 8 register adds per turn — v4's measured
//     laws respected: byte-grain RMWs the OOO core overlaps, cursors in
//     `let mut` registers, no serial accumulator, one handle per strike.
//
// The chassis is v4's, unchanged where it won: one `os_acquire` in `spawn`,
// region recycled, in-place word-grain `clear` (4 stores/iter), word-grain
// SWAR count walk with the ladder inline, two words per iteration, two
// independent partial sums. v4's two measured REJECTS (register aggregation,
// L1 segmentation) are not re-tried — those lessons are recorded in v4's
// header.
//
// The count: every live bit is a wheel candidate; composites among them are
// exactly the struck bits (any wheel composite has a least prime factor
// p >= 7 and a wheel-resident cofactor >= p, so the f-from-f² walk reaches
// it). Clear bits = candidate 1 (never struck, not prime) + the 78,495
// primes that are not 2, 3, 5. With 266,666 live bits and the 6 dead bits
// of byte 33,333 plus the pad never set:
//   count = 3 + (266,666 - set - 1) = 266,668 - set.
// The per-pass validator still demands exactly 78,498 — a wrong count
// raises and no score posts.
//
// Our line is `cklang;<passes>;<seconds>;1;algorithm=wheel,faithful=yes,bits=1`
// — same storage discipline (one bit per candidate), same per-pass
// validation, but the wheel class declared for what it is.
//
// Measured (2026-07-18, same-core 5 s races, i9-14900KS P-core pinned,
// `--opt speed`, every pass 78,498-validated, post-turbofish-§1b toolchain):
// wheel 54,152 / 53,837 passes vs the base-class v4's 11,571 on the same
// binary — ×4.68. The validator's crash-or-clean was negative-tested: an
// off-by-one count formula crashes on the first pass and posts nothing.

mod Main

trait Error { hint: String }

data SieveBroken composes Error {
  Count,
}

// --- The sieve (the garage pass, wheel-30, cursors `let mut`) ---------------

// Strike every wheel-resident multiple f·m (m wheel-resident, m >= f — the
// first strike is f·f) of the sieving factor `f`, whose wheel index is `fi`
// (f = 30·block + W[fi]). `sel` is the caller's primality probe of f's own
// bit as 0/1; it scales every byte limit, so a composite f (sel = 0) pays
// the setup and then every walk condition is false — a call in a `match`
// arm is not a lowered Floor IR form, so the skip is arithmetic, not a
// branch around the call.
//
// Setup (once per prime, straight-line k = 0..7): the first wheel turn's 8
// multipliers m_k (m_0 = f, then the gap table), and for each the multiple
// n_k = f·m_k, its start byte q_k = n_k/30 (magic divide), its residue
// r_k = n_k mod 30 — CONSTANT for all later turns, since a turn adds 30f —
// its mask (the residue's bit), and its exact byte limit
// l_k = (999,999 - r_k)/30 + 1: byte c holds candidate 30c + r_k, so
// c < l_k is exactly n <= 999,999.
//
// Hot loop (one wheel turn): 8 independent byte RMWs, 8 register adds of f.
// m_7 is the turn's largest multiplier, so `c7 < l7` proves the whole turn
// is in range. The 4,761 bound is f = 7's exact turn count:
// n_7 = 7·(31 + 30t) <= 999,999 -> t <= 4,760.
//
// Epilogue: after the turn loop each class has AT MOST ONE strike left
// (m_7 - m_0 <= 28, so the next turn overshoots by > 2f), hence eight
// exact while<1> single-strike loops.
fn strike_wheel(flags: Region, tabs: Region, f: Int, fi: Int, sel: Int) -> Int {
  let n0 = f * f;
  let q0 = Floor::sshr::<Int>(n0 * 2290649225, 36);
  let r0 = n0 - q0 * 30;
  let ro0 = 8 + r0;
  let k0 = Floor::load::<u8>(Floor::address_at(tabs, ro0::u64));
  let d0 = 999999 - r0;
  let l0 = (Floor::sshr::<Int>(d0 * 2290649225, 36) + 1) * sel;
  let g0 = Floor::load::<u8>(Floor::address_at(tabs, fi::u64));
  let g0w = g0::u64;
  let g0i = g0w::Int;
  let m1 = f + g0i;
  let i1 = Floor::band::<Int>(fi + 1, 7);
  let n1 = f * m1;
  let q1 = Floor::sshr::<Int>(n1 * 2290649225, 36);
  let r1 = n1 - q1 * 30;
  let ro1 = 8 + r1;
  let k1 = Floor::load::<u8>(Floor::address_at(tabs, ro1::u64));
  let d1 = 999999 - r1;
  let l1 = (Floor::sshr::<Int>(d1 * 2290649225, 36) + 1) * sel;
  let g1 = Floor::load::<u8>(Floor::address_at(tabs, i1::u64));
  let g1w = g1::u64;
  let g1i = g1w::Int;
  let m2 = m1 + g1i;
  let i2 = Floor::band::<Int>(i1 + 1, 7);
  let n2 = f * m2;
  let q2 = Floor::sshr::<Int>(n2 * 2290649225, 36);
  let r2 = n2 - q2 * 30;
  let ro2 = 8 + r2;
  let k2 = Floor::load::<u8>(Floor::address_at(tabs, ro2::u64));
  let d2 = 999999 - r2;
  let l2 = (Floor::sshr::<Int>(d2 * 2290649225, 36) + 1) * sel;
  let g2 = Floor::load::<u8>(Floor::address_at(tabs, i2::u64));
  let g2w = g2::u64;
  let g2i = g2w::Int;
  let m3 = m2 + g2i;
  let i3 = Floor::band::<Int>(i2 + 1, 7);
  let n3 = f * m3;
  let q3 = Floor::sshr::<Int>(n3 * 2290649225, 36);
  let r3 = n3 - q3 * 30;
  let ro3 = 8 + r3;
  let k3 = Floor::load::<u8>(Floor::address_at(tabs, ro3::u64));
  let d3 = 999999 - r3;
  let l3 = (Floor::sshr::<Int>(d3 * 2290649225, 36) + 1) * sel;
  let g3 = Floor::load::<u8>(Floor::address_at(tabs, i3::u64));
  let g3w = g3::u64;
  let g3i = g3w::Int;
  let m4 = m3 + g3i;
  let i4 = Floor::band::<Int>(i3 + 1, 7);
  let n4 = f * m4;
  let q4 = Floor::sshr::<Int>(n4 * 2290649225, 36);
  let r4 = n4 - q4 * 30;
  let ro4 = 8 + r4;
  let k4 = Floor::load::<u8>(Floor::address_at(tabs, ro4::u64));
  let d4 = 999999 - r4;
  let l4 = (Floor::sshr::<Int>(d4 * 2290649225, 36) + 1) * sel;
  let g4 = Floor::load::<u8>(Floor::address_at(tabs, i4::u64));
  let g4w = g4::u64;
  let g4i = g4w::Int;
  let m5 = m4 + g4i;
  let i5 = Floor::band::<Int>(i4 + 1, 7);
  let n5 = f * m5;
  let q5 = Floor::sshr::<Int>(n5 * 2290649225, 36);
  let r5 = n5 - q5 * 30;
  let ro5 = 8 + r5;
  let k5 = Floor::load::<u8>(Floor::address_at(tabs, ro5::u64));
  let d5 = 999999 - r5;
  let l5 = (Floor::sshr::<Int>(d5 * 2290649225, 36) + 1) * sel;
  let g5 = Floor::load::<u8>(Floor::address_at(tabs, i5::u64));
  let g5w = g5::u64;
  let g5i = g5w::Int;
  let m6 = m5 + g5i;
  let i6 = Floor::band::<Int>(i5 + 1, 7);
  let n6 = f * m6;
  let q6 = Floor::sshr::<Int>(n6 * 2290649225, 36);
  let r6 = n6 - q6 * 30;
  let ro6 = 8 + r6;
  let k6 = Floor::load::<u8>(Floor::address_at(tabs, ro6::u64));
  let d6 = 999999 - r6;
  let l6 = (Floor::sshr::<Int>(d6 * 2290649225, 36) + 1) * sel;
  let g6 = Floor::load::<u8>(Floor::address_at(tabs, i6::u64));
  let g6w = g6::u64;
  let g6i = g6w::Int;
  let m7 = m6 + g6i;
  let n7 = f * m7;
  let q7 = Floor::sshr::<Int>(n7 * 2290649225, 36);
  let r7 = n7 - q7 * 30;
  let ro7 = 8 + r7;
  let k7 = Floor::load::<u8>(Floor::address_at(tabs, ro7::u64));
  let d7 = 999999 - r7;
  let l7 = (Floor::sshr::<Int>(d7 * 2290649225, 36) + 1) * sel;
  let mut c0: Int = q0;
  let mut c1: Int = q1;
  let mut c2: Int = q2;
  let mut c3: Int = q3;
  let mut c4: Int = q4;
  let mut c5: Int = q5;
  let mut c6: Int = q6;
  let mut c7: Int = q7;
  while<4761> c7 < l7 {
    let h0 = Floor::address_at(flags, c0::u64);
    Floor::store::<u8>(h0, Floor::bor::<u8>(Floor::load::<u8>(h0), k0));
    let h1 = Floor::address_at(flags, c1::u64);
    Floor::store::<u8>(h1, Floor::bor::<u8>(Floor::load::<u8>(h1), k1));
    let h2 = Floor::address_at(flags, c2::u64);
    Floor::store::<u8>(h2, Floor::bor::<u8>(Floor::load::<u8>(h2), k2));
    let h3 = Floor::address_at(flags, c3::u64);
    Floor::store::<u8>(h3, Floor::bor::<u8>(Floor::load::<u8>(h3), k3));
    let h4 = Floor::address_at(flags, c4::u64);
    Floor::store::<u8>(h4, Floor::bor::<u8>(Floor::load::<u8>(h4), k4));
    let h5 = Floor::address_at(flags, c5::u64);
    Floor::store::<u8>(h5, Floor::bor::<u8>(Floor::load::<u8>(h5), k5));
    let h6 = Floor::address_at(flags, c6::u64);
    Floor::store::<u8>(h6, Floor::bor::<u8>(Floor::load::<u8>(h6), k6));
    let h7 = Floor::address_at(flags, c7::u64);
    Floor::store::<u8>(h7, Floor::bor::<u8>(Floor::load::<u8>(h7), k7));
    c0 with mut c0 + f;
    c1 with mut c1 + f;
    c2 with mut c2 + f;
    c3 with mut c3 + f;
    c4 with mut c4 + f;
    c5 with mut c5 + f;
    c6 with mut c6 + f;
    c7 with mut c7 + f;
  }
  while<1> c0 < l0 {
    let e0 = Floor::address_at(flags, c0::u64);
    Floor::store::<u8>(e0, Floor::bor::<u8>(Floor::load::<u8>(e0), k0));
    c0 with mut c0 + f;
  }
  while<1> c1 < l1 {
    let e1 = Floor::address_at(flags, c1::u64);
    Floor::store::<u8>(e1, Floor::bor::<u8>(Floor::load::<u8>(e1), k1));
    c1 with mut c1 + f;
  }
  while<1> c2 < l2 {
    let e2 = Floor::address_at(flags, c2::u64);
    Floor::store::<u8>(e2, Floor::bor::<u8>(Floor::load::<u8>(e2), k2));
    c2 with mut c2 + f;
  }
  while<1> c3 < l3 {
    let e3 = Floor::address_at(flags, c3::u64);
    Floor::store::<u8>(e3, Floor::bor::<u8>(Floor::load::<u8>(e3), k3));
    c3 with mut c3 + f;
  }
  while<1> c4 < l4 {
    let e4 = Floor::address_at(flags, c4::u64);
    Floor::store::<u8>(e4, Floor::bor::<u8>(Floor::load::<u8>(e4), k4));
    c4 with mut c4 + f;
  }
  while<1> c5 < l5 {
    let e5 = Floor::address_at(flags, c5::u64);
    Floor::store::<u8>(e5, Floor::bor::<u8>(Floor::load::<u8>(e5), k5));
    c5 with mut c5 + f;
  }
  while<1> c6 < l6 {
    let e6 = Floor::address_at(flags, c6::u64);
    Floor::store::<u8>(e6, Floor::bor::<u8>(Floor::load::<u8>(e6), k6));
    c6 with mut c6 + f;
  }
  while<1> c7 < l7 {
    let e7 = Floor::address_at(flags, c7::u64);
    Floor::store::<u8>(e7, Floor::bor::<u8>(Floor::load::<u8>(e7), k7));
    c7 with mut c7 + f;
  }
  0
}

// Count the set bits of one 64-bit flag word — the textbook SWAR
// Hamming-weight ladder, byte-for-byte v4's (see that header for the
// overflow-free arithmetic). Used off the hot walk only; the count walk
// runs the ladder inline.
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

// Reset the flag region to all-clear IN PLACE at WORD grain, v4's clear on
// the wheel's size: 4,168 words (33,344 bytes — the 33,334 live bytes plus
// 10 pad bytes so the walk is whole words with no tail), four independent
// stores per iteration, 1,042 exact quads.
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

// One full wheel pass over the RECYCLED flag region: clear in place, run
// the factor walk (wheel-resident f from 7 while f² <= 10^6 — 265 exact
// candidates 7..997; composite f is skipped by its own bit, so only primes
// pay a strike setup), then the word-grain count walk. `f`/`fi`, the word
// cursor and the partial sums are `let mut` register cursors (the register
// law). Count formula: see the header — 266,668 - set.
fn run_pass(flags: Region, tabs: Region) -> Int {
  clear(flags);
  let mut f: Int = 7;
  let mut fi: Int = 1;
  while<265> f * f < 1000001 {
    let fq = Floor::sshr::<Int>(f * 2290649225, 36);
    let fr = f - fq * 30;
    let fro = 8 + fr;
    let fmask = Floor::load::<u8>(Floor::address_at(tabs, fro::u64));
    let fbyte = Floor::load::<u8>(Floor::address_at(flags, fq::u64));
    let fhit = Floor::band::<u8>(fbyte, fmask);
    let sel = match fhit == 0::u8 {
      true  -> 1
      false -> 0
    };
    let z = strike_wheel(flags, tabs, f, fi, sel);
    let fg = Floor::load::<u8>(Floor::address_at(tabs, fi::u64));
    let fgw = fg::u64;
    let fgi = fgw::Int;
    f with mut f + fgi;
    fi with mut Floor::band::<Int>(fi + 1, 7);
  }
  // Count walk at WORD grain, v4's inline two-ladder walk on the wheel's
  // 4,168 words = 2,084 even pairs; the pad words are always zero and the
  // 6 dead bits of byte 33,333 are never struck, so summing the whole
  // region is summing the struck candidates.
  let mut set: Int = 0;
  let mut set2: Int = 0;
  let mut w: Int = 0;
  while<2084> w < 33344 {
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
// wheel's shape as DATA):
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
