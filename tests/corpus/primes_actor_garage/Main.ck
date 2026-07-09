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
// ASCII bytes straight into a Region that `Sys::write_bytes` emits — no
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
  let marked = Memory::load::<u8>(Memory::handle_at::<u8>(flags, f));
  let start = match marked == 0::<u8> {
    true  -> f * f
    false -> 1000001
  };
  let step = f + f;
  Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 8), start);
  while<166666> Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 8)) < 1000001 {
    let j = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 8));
    Memory::store::<u8>(Memory::handle_at::<u8>(flags, j), 1::<u8>);
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 8), j + step);
  }
}

// One full sieve pass: acquire a FRESH zero-filled flag region (the faithful
// per-pass allocation), run the factor walk then the count walk, release the
// region, and return the prime count. Scratch words: [0] factor f, [8]
// strike's j, [16] count walk's i, [24] running count.
fn run_pass() -> Int {
  let flags = Memory::os_acquire(1000001);
  let scratch = Memory::os_acquire(64);
  // Factor walk over ODD f only: start at 3, step by 2 (f + 2). Even factors
  // are skipped entirely — 2 is the only even prime, pre-counted below. Odd
  // f from 3..999 = 499 passes (marked composite f no-op inside `strike`).
  Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 0), 3);
  while<499> Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 0)) * Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 0)) < 1000001 {
    let f = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 0));
    strike(flags, scratch, f);
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 0), f + 2);
  }
  // Count walk over ODD candidates only: pre-count the prime 2 (scratch[24] =
  // 1), then walk i = 3, 5, .. counting unmarked odds. Evens are never struck,
  // so they are excluded by the stride, not by their flag. i = 3..999999 =
  // 499,999 passes.
  Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 24), 1);
  Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 16), 3);
  while<499999> Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 16)) < 1000001 {
    let i = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 16));
    let flag = Memory::load::<u8>(Memory::handle_at::<u8>(flags, i));
    let inc = match flag == 0::<u8> {
      true  -> 1
      false -> 0
    };
    let c = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 24));
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 24), c + inc);
    Memory::store::<Int>(Memory::handle_at::<Int>(scratch, 16), i + 2);
  }
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(scratch, 24));
  Memory::os_release(scratch, 64);
  Memory::os_release(flags, 1000001);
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
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 0), 1);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 8), 10);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 16), 100);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 24), 1000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 32), 10000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 40), 100000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 48), 1000000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 56), 10000000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 64), 100000000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 72), 1000000000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 80), 10000000000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 88), 100000000000);
  Memory::store::<Int>(Memory::handle_at::<Int>(pw, 96), 1000000000000);
}

// Fill the glyph table `gl` (U8 bytes): gl[0..9] = '0'..'9' (ASCII 48..57),
// gl[10] = '.' (46). A glyph is copied byte-to-byte (load::<u8> -> store::<u8>,
// both inline) so no U8 value ever crosses a function boundary.
fn fill_glyphs(gl: Region) -> Unit {
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 0), 48::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 1), 49::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 2), 50::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 3), 51::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 4), 52::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 5), 53::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 6), 54::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 7), 55::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 8), 56::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 9), 57::<u8>);
  Memory::store::<u8>(Memory::handle_at::<u8>(gl, 10), 46::<u8>);
}

// Extract the digit at place `pw[idx]` from the remaining value held in
// `work[0]`: subtract the place value up to nine times, decrementing the
// remainder IN PLACE and returning the count (0..9). Division-free — this
// three-line loop is what stands in for `/` and `%`.
fn digit_at(pw: Region, work: Region, idx: Int) -> Int {
  let place = Memory::load::<Int>(Memory::handle_at::<Int>(pw, idx * 8));
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 32), 0);
  while<9> Memory::load::<Int>(Memory::handle_at::<Int>(work, 0)) >= place {
    let rem = Memory::load::<Int>(Memory::handle_at::<Int>(work, 0));
    Memory::store::<Int>(Memory::handle_at::<Int>(work, 0), rem - place);
    let d = Memory::load::<Int>(Memory::handle_at::<Int>(work, 32));
    Memory::store::<Int>(Memory::handle_at::<Int>(work, 32), d + 1);
  }
  Memory::load::<Int>(Memory::handle_at::<Int>(work, 32))
}

// Write glyph `gl[slot]` into `buf` at the current length `work[8]`, then
// advance the length by `keep` (1 to keep the glyph, 0 to let the next write
// overwrite it — how leading zeros are suppressed without a branch).
fn put_glyph(buf: Region, gl: Region, work: Region, slot: Int, keep: Int) -> Unit {
  let len = Memory::load::<Int>(Memory::handle_at::<Int>(work, 8));
  let ch = Memory::load::<u8>(Memory::handle_at::<u8>(gl, slot));
  Memory::store::<u8>(Memory::handle_at::<u8>(buf, len), ch);
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 8), len + keep);
}

// Render `n` as decimal into `buf`, returning the byte length. Walk places
// from 10^12 down to 10^0; suppress leading zeros (`started`) but always emit
// the units place (`idx == 0`) so zero renders as "0". work: [0] rem, [8]
// len, [16] started, [24] idx, [32] digit.
fn emit_int(buf: Region, pw: Region, gl: Region, work: Region, n: Int) -> Int {
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 0), n);
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 8), 0);
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 16), 0);
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 24), 12);
  while<13> Memory::load::<Int>(Memory::handle_at::<Int>(work, 24)) >= 0 {
    let idx = Memory::load::<Int>(Memory::handle_at::<Int>(work, 24));
    let digit = digit_at(pw, work, idx);
    let prev = Memory::load::<Int>(Memory::handle_at::<Int>(work, 16));
    let started = match digit > 0 {
      true  -> 1
      false -> prev
    };
    Memory::store::<Int>(Memory::handle_at::<Int>(work, 16), started);
    let last = match idx == 0 {
      true  -> 1
      false -> 0
    };
    let keep = match started == 1 {
      true  -> 1
      false -> last
    };
    put_glyph(buf, gl, work, digit, keep);
    Memory::store::<Int>(Memory::handle_at::<Int>(work, 24), idx - 1);
  }
  Memory::load::<Int>(Memory::handle_at::<Int>(work, 8))
}

// Render `ns` nanoseconds as decimal SECONDS ("S.fffffffff", nine fraction
// digits) into `buf`, returning the byte length. Walk places from 10^10 down
// to 10^0: idx >= 9 is the seconds part (leading zeros suppressed, but the
// units place `idx == 9` is forced so the seconds are never empty), idx <= 8
// is the nine-digit fraction (every digit kept), and a '.' (glyph slot 10) is
// written just before the first fraction digit (idx == 8).
fn emit_seconds(buf: Region, pw: Region, gl: Region, work: Region, ns: Int) -> Int {
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 0), ns);
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 8), 0);
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 16), 0);
  Memory::store::<Int>(Memory::handle_at::<Int>(work, 24), 10);
  while<11> Memory::load::<Int>(Memory::handle_at::<Int>(work, 24)) >= 0 {
    let idx = Memory::load::<Int>(Memory::handle_at::<Int>(work, 24));
    let dot = match idx == 8 {
      true  -> 1
      false -> 0
    };
    put_glyph(buf, gl, work, 10, dot);
    let digit = digit_at(pw, work, idx);
    let prev = Memory::load::<Int>(Memory::handle_at::<Int>(work, 16));
    let started = match digit > 0 {
      true  -> 1
      false -> prev
    };
    Memory::store::<Int>(Memory::handle_at::<Int>(work, 16), started);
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
    Memory::store::<Int>(Memory::handle_at::<Int>(work, 24), idx - 1);
  }
  Memory::load::<Int>(Memory::handle_at::<Int>(work, 8))
}

// --- The actor: race for five seconds, then report -------------------------

actor Main {
  spawn() -> Unit {
    let pw = Memory::os_acquire(128);
    let gl = Memory::os_acquire(16);
    let work = Memory::os_acquire(128);
    let out = Memory::os_acquire(64);
    let ctl = Memory::os_acquire(64);
    fill_powers(pw);
    fill_glyphs(gl);
    // ctl: [0] passes, [8] deadline (start + 5,000,000,000 ns).
    Memory::store::<Int>(Memory::handle_at::<Int>(ctl, 0), 0);
    let start = Time::now();
    Memory::store::<Int>(Memory::handle_at::<Int>(ctl, 8), start + 5000000000);
    // Race: one verified sieve per iteration until the deadline passes. The
    // 100,000 bound is a safety ceiling (a 1M-flag byte sieve cannot run
    // under ~50 us, so 5 s cannot reach it) — the loop exits on the clock,
    // never the bound.
    while<100000> Time::now() < Memory::load::<Int>(Memory::handle_at::<Int>(ctl, 8)) {
      let count = run_pass();
      let g = want_count(count);
      let p = Memory::load::<Int>(Memory::handle_at::<Int>(ctl, 0));
      Memory::store::<Int>(Memory::handle_at::<Int>(ctl, 0), p + 1);
    }
    let elapsed = Time::now() - start;
    let passes = Memory::load::<Int>(Memory::handle_at::<Int>(ctl, 0));
    // Emit the drag-race line: literals via Sys::write (String), the two
    // rendered numbers via Sys::write_bytes (the digit Region).
    Sys::write(1, "cklang;");
    let n1 = emit_int(out, pw, gl, work, passes);
    Sys::write_bytes(1, out, n1);
    Sys::write(1, ";");
    let n2 = emit_seconds(out, pw, gl, work, elapsed);
    Sys::write_bytes(1, out, n2);
    Sys::write(1, ";1;algorithm=base,faithful=yes,bits=8\n");
    Memory::os_release(ctl, 64);
    Memory::os_release(out, 64);
    Memory::os_release(work, 128);
    Memory::os_release(gl, 16);
    Memory::os_release(pw, 128);
  }

  test {}
}
