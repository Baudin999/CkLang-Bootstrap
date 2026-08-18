// Stdio — impl: the three standard descriptors in pure CkLang over the floor.
// Public surface + prose in Stdio.ckh. Every operation bottoms out in ONE
// `Floor::write_bytes` / `Floor::read_bytes` — the `write`(2) / `read`(2)
// syscall the compiler emits through the hand-asm `ck_syscall` trampoline. No
// libc, no `ck_rt`, no `= intrinsic`, no floor change: the leaves this unit
// needs have been in `Floor.ckh` since the IO widening (owner, 2026-07-19).
//
// DEPENDENCIES: `Floor`, and the four Alloc-free selectors of `Bytes` (`at`,
// `put`, `of_str`, `str_len`). `Alloc` is NOT among them, on purpose — it is
// CONDEMNED (Alloc.ckh, #49/#52) and the self-hosted stdlib excises it, so a
// console resting on it would not port. That is what costs this file its `++`
// (allocates) and its `Prelude::show_i64` (allocates): `line` writes twice and
// `int_into` renders into the caller's scratch.
//
// LOOP SHAPE: `let mut` loop-carried locals with a declared `while<N>` bound,
// the form `tests/corpus/ml_tictactoe/Main.ck` runs on. `Bytes.ck`'s older
// memory-held-cursor shape is not used here — it acquires a scratch region per
// call, which is the `Alloc` dependency this unit exists without.

mod Stdio

// ── Output ────────────────────────────────────────────────────────────────

// One `write`(2) of the String's own ABI words: `Bytes::of_str` reads its
// `(position, len)` rep as a region and `Bytes::str_len` reads the length.
fn write_str(fd: i64, s: String) -> Unit =
  Floor::write_bytes(fd, Bytes::of_str(s), Bytes::str_len(s)::i64)

// fd 1.
fn out(s: String) -> Unit = write_str(1::i64, s)

// fd 2.
fn err(s: String) -> Unit = write_str(2::i64, s)

// The one `"\n"` byte, from the literal's own rodata bytes.
fn newline(fd: i64) -> Unit = Floor::write_bytes(fd, Bytes::of_str("\n"::String), 1::i64)

// `s` then the newline — TWO writes. See the header: one write would need
// `s ++ "\n"`, and `Concat<String, ..>` mmaps a fresh region per call.
fn line(s: String) -> Unit {
  out(s);
  newline(1::i64)
}

fn err_line(s: String) -> Unit {
  err(s);
  newline(2::i64)
}

// The rendered-buffer form: bytes the caller already built, out in one syscall.
fn write_region(fd: i64, r: Region, len: Int) -> Unit = Floor::write_bytes(fd, r, len::i64)

// One byte, through a caller-owned region — the floor writes FROM MEMORY, so
// even a single byte needs an address to write from.
fn write_byte(fd: i64, scratch: Region, b: u8) -> Unit {
  Bytes::put(scratch, 0, b);
  Floor::write_bytes(fd, scratch, 1::i64)
}

// ── Numbers, without allocating ───────────────────────────────────────────

// Decimal digit count of `n`, sign excluded — at least 1 (`digits_of(0)` is 1).
// Module-private: it is `int_into`'s arithmetic, not a surface.
fn digits_of(n: Int) -> Int {
  let mut v: Int = n / 10;
  let mut d: Int = 1;
  while<20> v != 0 {
    v with mut v / 10;
    d with mut d + 1;
  }
  d
}

// Render `n` into `scratch` at offset 0 and return the length. The digits are
// laid right-to-left into their final places, so no move and no second buffer:
// the width is known before the first digit is written.
//
// i64::MIN-EXACT, and that is why the running value stays SIGNED and is never
// negated: `-n` overflows at the minimum. A negative remainder becomes its
// digit with `48 - rem`, exactly as `Prelude::show_i64` does it.
fn int_into(scratch: Region, n: Int) -> Int {
  let neg = match n < 0 { true -> 1  false -> 0 };
  let len = digits_of(n) + neg;
  // '-' at offset 0. When `n` is non-negative this byte is the first digit's
  // slot and the loop below overwrites it, so no branch is needed.
  Bytes::put(scratch, 0, 45::u8);
  let mut v: Int = n;
  let mut i: Int = len - 1;
  while<20> i >= neg {
    let rem = v % 10;
    let digit = match rem < 0 {
      true  -> 48 - rem
      false -> 48 + rem
    };
    Bytes::put(scratch, i, digit::u8);
    v with mut v / 10;
    i with mut i - 1;
  }
  len
}

fn write_int(fd: i64, scratch: Region, n: Int) -> Unit {
  let len = int_into(scratch, n);
  Floor::write_bytes(fd, scratch, len::i64)
}

// ── Input: the control block ──────────────────────────────────────────────

// `ctl`'s five words are named by these three, and nowhere else. A caller that
// pokes offset 32 by hand has to know a layout that is this unit's business,
// and — on the test path — cannot: a `Floor::load` written directly in a
// `test fn` body does not lower (capability cell
// `a_floor_load_in_a_test_fn_body_does_not_lower`), while this cross-module
// call does. So the accessors are both the better surface and the only one
// that works from both entries.

// Prepare `ctl` to read fd 0: nothing buffered, a `cap`-byte refill, lines cut
// at `limit`. The zeroing matters — a `ctl` reused across two streams would
// otherwise start with the previous one's cursor.
fn prepare(ctl: Region, cap: Int, limit: Int) -> Unit {
  Floor::store::<Int>(Floor::address_at(ctl, 0::usize), 0);
  Floor::store::<Int>(Floor::address_at(ctl, 8::usize), 0);
  Floor::store::<Int>(Floor::address_at(ctl, 16::usize), cap);
  Floor::store::<Int>(Floor::address_at(ctl, 24::usize), limit);
  Floor::store::<Int>(Floor::address_at(ctl, 32::usize), 0)
}

// Prepare `ctl` over a buffer the caller has ALREADY filled with `filled`
// bytes, and never refill it: `cap` is 0, so the refill after those bytes is a
// 0-byte read — end of input, deterministically, with no descriptor involved.
// This is scripted console input, and it is why the `Console` effect's test
// mock has nothing to fake on the read side (Console.ckh).
fn script(ctl: Region, filled: Int, limit: Int) -> Unit {
  Floor::store::<Int>(Floor::address_at(ctl, 0::usize), filled);
  Floor::store::<Int>(Floor::address_at(ctl, 8::usize), 0);
  Floor::store::<Int>(Floor::address_at(ctl, 16::usize), 0);
  Floor::store::<Int>(Floor::address_at(ctl, 24::usize), limit);
  Floor::store::<Int>(Floor::address_at(ctl, 32::usize), 0)
}

// The last `read_line` result: the byte count, or -1 at end of input. THE way
// to read it after `Console::read_line`, whose operation cannot return one.
fn last_len(ctl: Region) -> Int = Floor::load::<Int>(Floor::address_at(ctl, 32::usize))

// ── Input ─────────────────────────────────────────────────────────────────

// The unmediated leaf: one `read`(2) from fd 0. `0` is end of input, negative
// is the kernel's error, and this unit reads both as "no more bytes".
fn read_chunk(buf: Region, cap: Int) -> Int = Floor::read_bytes(0::i64, buf, cap::i64)::Int

// The next byte, or -1 at end of input.
//
// The chunk is refilled ONLY when the cursor has spent the last one, which is
// what makes one call consume exactly one byte whether stdin is a terminal
// (one line per read) or a pipe (the whole input in a single read). That
// property is the reason a console reader can be gated by a scripted test with
// no TTY at all — it is `ml_tictactoe`'s `next_move_cell` finding, generalized.
//
// Straight-line, no early return: every branch is a `match` over an Int flag
// and the two `ctl` words are stored exactly once, so the cursor cannot be
// left half-advanced by any path.
fn read_byte(ctl: Region, buf: Region) -> Int {
  let fill   = Floor::load::<Int>(Floor::address_at(ctl, 0::usize));
  let cursor = Floor::load::<Int>(Floor::address_at(ctl, 8::usize));
  let cap    = Floor::load::<Int>(Floor::address_at(ctl, 16::usize));
  let spent  = match cursor >= fill { true -> 1  false -> 0 };
  let got    = match spent == 1 { true -> Floor::read_bytes(0::i64, buf, cap::i64)::Int  false -> fill };
  let fill2  = match spent == 1 { true -> got  false -> fill };
  let pos    = match spent == 1 { true -> 0    false -> cursor };
  let live   = match fill2 > 0 { true -> 1  false -> 0 };
  // `pos` is in range whenever `live`: a fresh chunk starts at 0 < fill2, and
  // an unspent chunk has cursor < fill. The clamp keeps the load in bounds on
  // the dead path, where its value is discarded.
  let safe   = match pos < fill2 { true -> pos  false -> 0 };
  let b      = Bytes::at(buf, safe)::Int;
  Floor::store::<Int>(Floor::address_at(ctl, 0::usize), match live == 1 { true -> fill2  false -> 0 });
  Floor::store::<Int>(Floor::address_at(ctl, 8::usize), match live == 1 { true -> pos + 1  false -> 0 });
  match live == 1 { true -> b  false -> 0 - 1 }
}

// One line into `out`, its length returned and also stored at `ctl[32]`.
//
// The `"\n"` is CONSUMED AND DISCARDED — it is the terminator, not content, so
// `line(read)` round-trips through `Stdio::line`. Three ways out, one loop:
// the terminator, `limit` bytes taken (the rest of an over-long line stays
// queued, so nothing is silently dropped), or end of input. End of input with
// bytes already taken returns those bytes — a final line without a newline is
// a line — and end of input with none returns -1, which is the ONLY way a
// caller learns the input is over. It cannot be `""`: `String` is structurally
// non-empty (docs/03-types.md), so an empty line and EOF would collide.
//
// The `while<65536>` bound is one region's capacity, the same ceiling
// `Bytes::copy` declares; `limit` cuts the loop far below it in practice.
fn read_line(ctl: Region, buf: Region, out: Region) -> Int {
  let limit = Floor::load::<Int>(Floor::address_at(ctl, 24::usize));
  let mut n: Int = 0;
  let mut done: Int = 0;                 // 0 scanning · 1 line complete · 2 input over
  while<65536> done == 0 {
    let b    = read_byte(ctl, buf);
    let over = match b < 0 { true -> 1  false -> 0 };
    let term = match b == 10 { true -> 1  false -> 0 };
    let keep = match over == 1 {
      true  -> 0
      false -> match term == 1 { true -> 0  false -> match n < limit { true -> 1  false -> 0 } }
    };
    // The slot is clamped into `out` and re-written with its own byte when the
    // byte is not kept, so a discarded terminator cannot disturb the line.
    let slot = match n < limit { true -> n  false -> 0 };
    let held = Bytes::at(out, slot);
    Bytes::put(out, slot, match keep == 1 { true -> b::u8  false -> held });
    let n2   = match keep == 1 { true -> n + 1  false -> n };
    let full = match n2 >= limit { true -> 1  false -> 0 };
    n with mut n2;
    done with mut match over == 1 {
      true  -> 2
      false -> match term == 1 { true -> 1  false -> full }
    };
  }
  let len = match done == 2 {
    true  -> match n > 0 { true -> n  false -> 0 - 1 }
    false -> n
  };
  Floor::store::<Int>(Floor::address_at(ctl, 32::usize), len);
  len
}
