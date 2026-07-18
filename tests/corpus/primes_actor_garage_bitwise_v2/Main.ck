// primes_actor_garage_bitwise_v2 — the `let mut` re-expression of
// `corpus/primes_actor_garage_bitwise` (the loop-carried-locals payoff; see
// that app's header for the bit-packing story and the drag-race rules). One
// difference, and only one: the CURSOR storage.
//
//   * bitwise:  every loop cursor / accumulator is a scratch-`Region` word —
//               `Floor::load`/`Floor::store` through `Floor::handle_at`, a
//               region-base reload before every access;
//   * here:     every loop cursor / accumulator is a `let mut` local — a
//               REGISTER value threaded through the loop head's block params,
//               mutated by `with mut` as an SSA rebind (the register law; owner
//               ruling, 2026-07-18 option b). The cursor rides a machine
//               register across the back-edge: no memory touched per iteration,
//               the region-handle indirection and its base reloads are gone,
//               and the per-pass scratch/ctl regions are not allocated at all.
//
// The flag region, the algorithm, the bounds, the per-pass 78,498 validator,
// and the report are unchanged. The division-free decimal formatter is
// byte-for-byte the bitwise app's: its in-place mutation (`work[0]` rem,
// `work[8]` len) crosses FUNCTION boundaries — a `Region` contract a
// body-local `let mut` cannot and should not express — and it runs once, off
// the clock. So any pass-count delta against `primes_actor_garage_bitwise` is
// the cursor lowering.
//
// Our line is `cklang;<passes>;<seconds>;1;algorithm=base,faithful=yes,bits=1`
// — identical to the bitwise version's: same algorithm, same faithfulness,
// same flag storage; only the compiler-facing cursor form differs.

mod Main

trait Error { hint: String }

data SieveBroken composes Error {
  Count,
}

// --- The sieve (the garage pass, flags bit-packed, cursors `let mut`) -------

// Strike the ODD multiples of odd `f` (from f*f, stepping by 2f) in the
// bit-packed flag region, IF `f`'s own bit is still clear (a set bit means
// composite — the start is pushed past the limit so the walk body never
// runs). Odd × odd is odd, and +2f keeps it odd, so every struck j is odd
// and owns the bit j >> 1. Cursor = `let mut j`, a threaded register — the
// scratch region (and its word [8]) is gone. The 166,666 bound is f=3's exact walk —
// (1000000-9)/6 + 1, the longest.
fn strike(flags: Region, f: Int) -> Unit {
  let fb = Floor::sshr::<Int>(f, 1);
  let fbyte = Floor::sshr::<Int>(fb, 3);
  let fbit = Floor::band::<Int>(fb, 7);
  let fword = Floor::load::<u8>(Floor::handle_at(flags, fbyte::<u64>));
  let fmask = Floor::ishl::<u8>(1::<u8>, fbit::<u8>);
  let fhit = Floor::band::<u8>(fword, fmask);
  let start = match fhit == 0::<u8> {
    true  -> f * f
    false -> 1000001
  };
  let step = f + f;
  let mut j: Int = start;
  while<166666> j < 1000001 {
    let b = Floor::sshr::<Int>(j, 1);
    let byte_off = Floor::sshr::<Int>(b, 3);
    let bit_in = Floor::band::<Int>(b, 7);
    let word = Floor::load::<u8>(Floor::handle_at(flags, byte_off::<u64>));
    let mask = Floor::ishl::<u8>(1::<u8>, bit_in::<u8>);
    Floor::store::<u8>(Floor::handle_at(flags, byte_off::<u64>), Floor::bor::<u8>(word, mask));
    j with mut j + step;
  }
}

// One full sieve pass: acquire a FRESH zero-filled flag region (the faithful
// per-pass allocation — 62,500 bytes = 500,000 bits, one per odd candidate
// below 1,000,000; the top odd 999,999 is bit 499,999 in byte 62,499), run
// the factor walk then the count walk, release the region, and return the
// prime count. The bitwise app's 64-byte scratch region is gone: factor `f`,
// count cursor `i`, and the running `count` are `let mut` register cursors.
fn run_pass() -> Int {
  let flags = Alloc::os_acquire(62500::<usize>);
  // Factor walk over ODD f only: start at 3, step by 2 (f + 2). Even factors
  // are skipped entirely — 2 is the only even prime, pre-counted below. Odd
  // f from 3..999 = 499 passes (marked composite f no-op inside `strike`).
  let mut f: Int = 3;
  while<499> f * f < 1000001 {
    strike(flags, f);
    f with mut f + 2;
  }
  // Count walk over ODD candidates only: pre-count the prime 2 (count = 1),
  // then walk i = 3, 5, .. counting the candidates whose bit i >> 1 is still
  // clear. Evens are never struck, so they are excluded by the stride, not by
  // a bit. i = 3..999999 = 499,999 passes. `count` is read AFTER the loop —
  // its final value rides the head param out past the loop exit.
  let mut count: Int = 1;
  let mut i: Int = 3;
  while<499999> i < 1000001 {
    let b = Floor::sshr::<Int>(i, 1);
    let byte_off = Floor::sshr::<Int>(b, 3);
    let bit_in = Floor::band::<Int>(b, 7);
    let word = Floor::load::<u8>(Floor::handle_at(flags, byte_off::<u64>));
    let mask = Floor::ishl::<u8>(1::<u8>, bit_in::<u8>);
    let hit = Floor::band::<u8>(word, mask);
    let inc = match hit == 0::<u8> {
      true  -> 1
      false -> 0
    };
    count with mut count + inc;
    i with mut i + 2;
  }
  Alloc::os_release(flags);
  count
}

// The per-pass validator (crash-or-clean): a pass whose count is not exactly
// pi(10^6) is a broken sieve and must NOT post a score, so it raises.
fn want_count(count: Int) -> Int {
  match count == 78498 {
    true  -> 0
    false -> Panic::raise(SieveBroken::Count, "a sieve pass counted a wrong number of primes under 1,000,000 — pi(10^6) is exactly 78,498; the drag-race result is invalid unless every pass agrees")
  }
}

// --- The decimal report: division-free, U8-free-at-the-boundary ------------
// (Byte-for-byte the bitwise app's — see this file's header for why the
// formatter keeps its `Region` cursors.)

// Fill the powers-of-ten table `pw` (Int words at byte offsets 0,8,..,96):
// pw[i*8] = 10^i for i in 0..12 (covers any value below 10^13 — passes are
// thousands, elapsed is ~5e9 ns). Explicit stores, not a computed loop: the
// literals ARE the table, greppable at a glance.
fn fill_powers(pw: Region) -> Unit {
  Floor::store::<Int>(Floor::handle_at(pw, 0::<u64>), 1);
  Floor::store::<Int>(Floor::handle_at(pw, 8::<u64>), 10);
  Floor::store::<Int>(Floor::handle_at(pw, 16::<u64>), 100);
  Floor::store::<Int>(Floor::handle_at(pw, 24::<u64>), 1000);
  Floor::store::<Int>(Floor::handle_at(pw, 32::<u64>), 10000);
  Floor::store::<Int>(Floor::handle_at(pw, 40::<u64>), 100000);
  Floor::store::<Int>(Floor::handle_at(pw, 48::<u64>), 1000000);
  Floor::store::<Int>(Floor::handle_at(pw, 56::<u64>), 10000000);
  Floor::store::<Int>(Floor::handle_at(pw, 64::<u64>), 100000000);
  Floor::store::<Int>(Floor::handle_at(pw, 72::<u64>), 1000000000);
  Floor::store::<Int>(Floor::handle_at(pw, 80::<u64>), 10000000000);
  Floor::store::<Int>(Floor::handle_at(pw, 88::<u64>), 100000000000);
  Floor::store::<Int>(Floor::handle_at(pw, 96::<u64>), 1000000000000);
}

// Fill the glyph table `gl` (U8 bytes): gl[0..9] = '0'..'9' (ASCII 48..57),
// gl[10] = '.' (46). A glyph is copied byte-to-byte (load::<u8> -> store::<u8>,
// both inline) so no U8 value ever crosses a function boundary.
fn fill_glyphs(gl: Region) -> Unit {
  Floor::store::<u8>(Floor::handle_at(gl, 0::<u64>), 48::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 1::<u64>), 49::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 2::<u64>), 50::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 3::<u64>), 51::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 4::<u64>), 52::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 5::<u64>), 53::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 6::<u64>), 54::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 7::<u64>), 55::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 8::<u64>), 56::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 9::<u64>), 57::<u8>);
  Floor::store::<u8>(Floor::handle_at(gl, 10::<u64>), 46::<u8>);
}

// Extract the digit at place `pw[idx]` from the remaining value held in
// `work[0]`: subtract the place value up to nine times, decrementing the
// remainder IN PLACE and returning the count (0..9). Division-free — this
// three-line loop is what stands in for `/` and `%`.
fn digit_at(pw: Region, work: Region, idx: Int) -> Int {
  let place_off = idx * 8;
  let place = Floor::load::<Int>(Floor::handle_at(pw, place_off::<u64>));
  Floor::store::<Int>(Floor::handle_at(work, 32::<u64>), 0);
  while<9> Floor::load::<Int>(Floor::handle_at(work, 0::<u64>)) >= place {
    let rem = Floor::load::<Int>(Floor::handle_at(work, 0::<u64>));
    Floor::store::<Int>(Floor::handle_at(work, 0::<u64>), rem - place);
    let d = Floor::load::<Int>(Floor::handle_at(work, 32::<u64>));
    Floor::store::<Int>(Floor::handle_at(work, 32::<u64>), d + 1);
  }
  Floor::load::<Int>(Floor::handle_at(work, 32::<u64>))
}

// Write glyph `gl[slot]` into `buf` at the current length `work[8]`, then
// advance the length by `keep` (1 to keep the glyph, 0 to let the next write
// overwrite it — how leading zeros are suppressed without a branch).
fn put_glyph(buf: Region, gl: Region, work: Region, slot: Int, keep: Int) -> Unit {
  let len = Floor::load::<Int>(Floor::handle_at(work, 8::<u64>));
  let ch = Floor::load::<u8>(Floor::handle_at(gl, slot::<u64>));
  Floor::store::<u8>(Floor::handle_at(buf, len::<u64>), ch);
  Floor::store::<Int>(Floor::handle_at(work, 8::<u64>), len + keep);
}

// Render `n` as decimal into `buf`, returning the byte length. Walk places
// from 10^12 down to 10^0; suppress leading zeros (`started`) but always emit
// the units place (`idx == 0`) so zero renders as "0". work: [0] rem, [8]
// len, [16] started, [24] idx, [32] digit.
fn emit_int(buf: Region, pw: Region, gl: Region, work: Region, n: Int) -> Int {
  Floor::store::<Int>(Floor::handle_at(work, 0::<u64>), n);
  Floor::store::<Int>(Floor::handle_at(work, 8::<u64>), 0);
  Floor::store::<Int>(Floor::handle_at(work, 16::<u64>), 0);
  Floor::store::<Int>(Floor::handle_at(work, 24::<u64>), 12);
  while<13> Floor::load::<Int>(Floor::handle_at(work, 24::<u64>)) >= 0 {
    let idx = Floor::load::<Int>(Floor::handle_at(work, 24::<u64>));
    let digit = digit_at(pw, work, idx);
    let prev = Floor::load::<Int>(Floor::handle_at(work, 16::<u64>));
    let started = match digit > 0 {
      true  -> 1
      false -> prev
    };
    Floor::store::<Int>(Floor::handle_at(work, 16::<u64>), started);
    let last = match idx == 0 {
      true  -> 1
      false -> 0
    };
    let keep = match started == 1 {
      true  -> 1
      false -> last
    };
    put_glyph(buf, gl, work, digit, keep);
    Floor::store::<Int>(Floor::handle_at(work, 24::<u64>), idx - 1);
  }
  Floor::load::<Int>(Floor::handle_at(work, 8::<u64>))
}

// Render `ns` nanoseconds as decimal SECONDS ("S.fffffffff", nine fraction
// digits) into `buf`, returning the byte length. Walk places from 10^10 down
// to 10^0: idx >= 9 is the seconds part (leading zeros suppressed, but the
// units place `idx == 9` is forced so the seconds are never empty), idx <= 8
// is the nine-digit fraction (every digit kept), and a '.' (glyph slot 10) is
// written just before the first fraction digit (idx == 8).
fn emit_seconds(buf: Region, pw: Region, gl: Region, work: Region, ns: Int) -> Int {
  Floor::store::<Int>(Floor::handle_at(work, 0::<u64>), ns);
  Floor::store::<Int>(Floor::handle_at(work, 8::<u64>), 0);
  Floor::store::<Int>(Floor::handle_at(work, 16::<u64>), 0);
  Floor::store::<Int>(Floor::handle_at(work, 24::<u64>), 10);
  while<11> Floor::load::<Int>(Floor::handle_at(work, 24::<u64>)) >= 0 {
    let idx = Floor::load::<Int>(Floor::handle_at(work, 24::<u64>));
    let dot = match idx == 8 {
      true  -> 1
      false -> 0
    };
    put_glyph(buf, gl, work, 10, dot);
    let digit = digit_at(pw, work, idx);
    let prev = Floor::load::<Int>(Floor::handle_at(work, 16::<u64>));
    let started = match digit > 0 {
      true  -> 1
      false -> prev
    };
    Floor::store::<Int>(Floor::handle_at(work, 16::<u64>), started);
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
    Floor::store::<Int>(Floor::handle_at(work, 24::<u64>), idx - 1);
  }
  Floor::load::<Int>(Floor::handle_at(work, 8::<u64>))
}

// --- The actor: race for five seconds, then report -------------------------

actor Main {
  spawn() -> Unit {
    let pw = Alloc::os_acquire(128::<usize>);
    let gl = Alloc::os_acquire(16::<usize>);
    let work = Alloc::os_acquire(128::<usize>);
    let out = Alloc::os_acquire(64::<usize>);
    fill_powers(pw);
    fill_glyphs(gl);
    // The bitwise app's ctl region is gone: the pass counter is a `let mut`
    // register cursor, the deadline an immutable `let`.
    let mut passes: Int = 0;
    let start = Time::now();
    let deadline = start + 5000000000;
    // Race: one verified sieve per iteration until the deadline passes. The
    // 100,000 bound is a safety ceiling (even the packed sieve's ~1.6M loop
    // iterations cannot run under ~50 us, so 5 s cannot reach it) — the loop
    // exits on the clock, never the bound.
    while<100000> Time::now() < deadline {
      let count = run_pass();
      let g = want_count(count);
      passes with mut passes + 1;
    }
    let elapsed = Time::now() - start;
    // Emit the drag-race line: literals via Floor::write_bytes over the
    // String ABI words, the two rendered numbers via the digit Region.
    let out_len = Bytes::str_len("cklang;"::<String>);
    Floor::write_bytes(1::<i64>, Bytes::of_str("cklang;"::<String>), out_len::<i64>);
    let n1 = emit_int(out, pw, gl, work, passes);
    Floor::write_bytes(1::<i64>, out, n1::<i64>);
    let out_len1 = Bytes::str_len(";"::<String>);
    Floor::write_bytes(1::<i64>, Bytes::of_str(";"::<String>), out_len1::<i64>);
    let n2 = emit_seconds(out, pw, gl, work, elapsed);
    Floor::write_bytes(1::<i64>, out, n2::<i64>);
    let out_len2 = Bytes::str_len(";1;algorithm=base,faithful=yes,bits=1\n"::<String>);
    Floor::write_bytes(1::<i64>, Bytes::of_str(";1;algorithm=base,faithful=yes,bits=1\n"::<String>), out_len2::<i64>);
    Alloc::os_release(out);
    Alloc::os_release(work);
    Alloc::os_release(gl);
    Alloc::os_release(pw);
  }

  test {}
}
