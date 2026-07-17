// primes_actor_garage — CkLang's entry in Dave Plummer's "Software Drag
// Racing" primes benchmark (github.com/PlummersSoftwareLLC/Primes, the
// `drag-race` branch). The rules, transcribed:
//
//   * sieve all primes up to 1,000,000 (pi(10^6) = 78,498 — the validator);
//   * run the sieve OVER AND OVER for at least 5 seconds, then stop as soon
//     as the in-flight pass finishes;
//   * report one line: `<label>;<passes>;<seconds>;<threads>;<tags>`.
//
// Our line is `cklang;<passes>;<seconds>;1;algorithm=base,faithful=yes,bits=8`.
//   - passes     — how many full sieves completed in the window (the SCORE);
//   - seconds     — the actual elapsed wall-clock (~5.0s), from `Time::now`;
//   - 1           — one actor, one thread;
//   - algorithm=base — the plain "next prime, clear its multiples" sieve,
//                      ODDS-ONLY: 2 is pre-counted, the factor walk steps by
//                      2 from 3, and strikes step by 2f, so no even cell is
//                      ever touched — half the iterations of the all-candidate
//                      form, still squarely a base algorithm;
//   - faithful=yes  — no external deps, the sieve owns its storage, and each
//                     pass ALLOCATES its flag region fresh at runtime
//                     (`os_acquire` per pass — the drag-race faithful rule);
//   - bits=8       — one BYTE per flag (the landed sieve has no bit ops yet;
//                    bit-packing to bits=1 is the next perf lever — it would
//                    cut the strike walk's memory traffic ~8x).
//
// Hosted in an ACTOR (not a bare `fn main`) so the run also emits the honest
// meta-observed span — the same reason `corpus/primes_actor` exists.
//
// EVERYTHING here is pure CkLang over the syscall floor. Two constraints of
// the landed language shape the code: integer `/` and `%` do not lower yet,
// and `U8` is not an ABI type (it cannot cross a function boundary — the
// `S1/FS4` frame is String / Int / floor-handle only). So the decimal report
// is rendered by a DIVISION-FREE formatter: a powers-of-ten table plus at
// most nine subtractions per digit (`emit_int` / `emit_seconds`), writing
// ASCII bytes straight into a Region that `Floor::write_bytes` emits — no
// integer division, no `U8` ever passed to a function.

mod Main

trait Error { hint: String }

data SieveBroken composes Error {
  Count,
}

// --- The sieve (byte-for-byte `corpus/primes`, wrapped as one pass) --------

// Strike the ODD multiples of odd `f` (from f*f, stepping by 2f) in the flag
// region, IF `f` is still unmarked (a marked `f` is composite — its start is
// pushed past the limit so the walk body never runs). Odd × odd is odd, and
// +2f keeps it odd, so no even cell is ever written. Cursor = scratch word
// [8]. The 166,666 bound is f=3's exact walk — (1000000-9)/6 + 1, the longest.
fn strike(flags: Region, scratch: Region, f: Int) -> Unit {
  let marked = Floor::load::<u8>(Floor::handle_at(flags, f::<u64>));
  let start = match marked == 0::<u8> {
    true  -> f * f
    false -> 1000001
  };
  let step = f + f;
  Floor::store::<Int>(Floor::handle_at(scratch, 8::<u64>), start);
  while<166666> Floor::load::<Int>(Floor::handle_at(scratch, 8::<u64>)) < 1000001 {
    let j = Floor::load::<Int>(Floor::handle_at(scratch, 8::<u64>));
    Floor::store::<u8>(Floor::handle_at(flags, j::<u64>), 1::<u8>);
    Floor::store::<Int>(Floor::handle_at(scratch, 8::<u64>), j + step);
  }
}

// One full sieve pass: acquire a FRESH zero-filled flag region (the faithful
// per-pass allocation), run the factor walk then the count walk, release the
// region, and return the prime count. Scratch words: [0] factor f, [8]
// strike's j, [16] count walk's i, [24] running count.
fn run_pass() -> Int {
  let flags = Alloc::os_acquire(1000001::<usize>);
  let scratch = Alloc::os_acquire(64::<usize>);
  // Factor walk over ODD f only: start at 3, step by 2 (f + 2). Even factors
  // are skipped entirely — 2 is the only even prime, pre-counted below. Odd
  // f from 3..999 = 499 passes (marked composite f no-op inside `strike`).
  Floor::store::<Int>(Floor::handle_at(scratch, 0::<u64>), 3);
  while<499> Floor::load::<Int>(Floor::handle_at(scratch, 0::<u64>)) * Floor::load::<Int>(Floor::handle_at(scratch, 0::<u64>)) < 1000001 {
    let f = Floor::load::<Int>(Floor::handle_at(scratch, 0::<u64>));
    strike(flags, scratch, f);
    Floor::store::<Int>(Floor::handle_at(scratch, 0::<u64>), f + 2);
  }
  // Count walk over ODD candidates only: pre-count the prime 2 (scratch[24] =
  // 1), then walk i = 3, 5, .. counting unmarked odds. Evens are never struck,
  // so they are excluded by the stride, not by their flag. i = 3..999999 =
  // 499,999 passes.
  Floor::store::<Int>(Floor::handle_at(scratch, 24::<u64>), 1);
  Floor::store::<Int>(Floor::handle_at(scratch, 16::<u64>), 3);
  while<499999> Floor::load::<Int>(Floor::handle_at(scratch, 16::<u64>)) < 1000001 {
    let i = Floor::load::<Int>(Floor::handle_at(scratch, 16::<u64>));
    let flag = Floor::load::<u8>(Floor::handle_at(flags, i::<u64>));
    let inc = match flag == 0::<u8> {
      true  -> 1
      false -> 0
    };
    let c = Floor::load::<Int>(Floor::handle_at(scratch, 24::<u64>));
    Floor::store::<Int>(Floor::handle_at(scratch, 24::<u64>), c + inc);
    Floor::store::<Int>(Floor::handle_at(scratch, 16::<u64>), i + 2);
  }
  let count = Floor::load::<Int>(Floor::handle_at(scratch, 24::<u64>));
  Alloc::os_release(scratch);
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
    let ctl = Alloc::os_acquire(64::<usize>);
    fill_powers(pw);
    fill_glyphs(gl);
    // ctl: [0] passes, [8] deadline (start + 5,000,000,000 ns).
    Floor::store::<Int>(Floor::handle_at(ctl, 0::<u64>), 0);
    let start = Time::now();
    Floor::store::<Int>(Floor::handle_at(ctl, 8::<u64>), start + 5000000000);
    // Race: one verified sieve per iteration until the deadline passes. The
    // 100,000 bound is a safety ceiling (a 1M-flag byte sieve cannot run
    // under ~50 us, so 5 s cannot reach it) — the loop exits on the clock,
    // never the bound.
    while<100000> Time::now() < Floor::load::<Int>(Floor::handle_at(ctl, 8::<u64>)) {
      let count = run_pass();
      let g = want_count(count);
      let p = Floor::load::<Int>(Floor::handle_at(ctl, 0::<u64>));
      Floor::store::<Int>(Floor::handle_at(ctl, 0::<u64>), p + 1);
    }
    let elapsed = Time::now() - start;
    let passes = Floor::load::<Int>(Floor::handle_at(ctl, 0::<u64>));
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
    let out_len2 = Bytes::str_len(";1;algorithm=base,faithful=yes,bits=8\n"::<String>);
    Floor::write_bytes(1::<i64>, Bytes::of_str(";1;algorithm=base,faithful=yes,bits=8\n"::<String>), out_len2::<i64>);
    Alloc::os_release(ctl);
    Alloc::os_release(out);
    Alloc::os_release(work);
    Alloc::os_release(gl);
    Alloc::os_release(pw);
  }

  test {}
}
