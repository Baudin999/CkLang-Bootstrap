// io_file_wayward — the first RUNTIME proof of `Floor::read_bytes` (the IO floor
// widening, owner 2026-07-19), and the headline for `Wayward.ck`: streaming a
// file of "unknown" size through FIXED, bounded, rotating memory.
//
// THE RUN. `fn main`:
//   1. carves a 1000-byte write buffer and fills it with a deterministic
//      pattern (byte i = (i + 5*(i>>8)) & 0xFF — a saw-tooth that is NOT slot-periodic, so a
//      mis-slotted read corrupts the checksum);
//   2. creates + writes `wayward.dat` (O_WRONLY|O_CREAT|O_TRUNC = 577, 0644),
//      then closes it;
//   3. reopens it read-only and STREAMS it through a 4-way wayward with 256-byte
//      slots. 1000 = 3×256 + 232 — deliberately NOT slot-aligned. Each iteration
//      `read_bytes(fd, current(w), 256)` slots the next chunk into the active
//      way; the returned count runs 256, 256, 256, 232, then 0 (EOF). The n
//      bytes are checksummed, and from the 2nd chunk on ONE byte of the previous
//      chunk is re-read via `lookback(w, 1)` and checked against its pattern
//      value — proving the ways stay RESIDENT until rotated out. Rotate, repeat.
//   4. exits 42 iff: 1000 bytes streamed, EOF (a 0-return) reached, the running
//      checksum equals the precomputed 128196, and every lookback held. Each
//      failure class has its own exit code (10/11/12/13) for debugging.
//
// Pure CkLang over the floor: the wayward is `Alloc::slice` offset arithmetic;
// the IO is the raw `openat`/`write_bytes`/`read_bytes`/`close` leaves. The
// stream loop's state is a memory-held control block (the `Bytes.ck` idiom) —
// an mmap'd region is zero-filled, so only the `ok` flag needs seeding.
//
// Control block `ctl` word layout (8-byte Int words, mmap-zeroed at acquire):
//   off 0:  eof   — 1 once a read returns 0
//   off 8:  head  — the wayward cursor (usize), threaded via `rotate`
//   off 16: total — bytes streamed so far
//   off 24: csum  — running checksum of the streamed bytes
//   off 32: idx   — chunk index (drives the "2nd chunk on" lookback gate)
//   off 40: ok    — 1 while every lookback has held (seeded to 1)

mod Main

// The deterministic source pattern: byte at position `pos` is
// `(pos + 5*(pos >> 8)) & 0xFF`. Built from supported floor ops only (`+`, `*`,
// `sshr`, `band`) — `%`/`/` (srem/sdiv) are not lowered on the primitive-operator
// path (the reason the primes apps avoid them). The `+ 5*(pos>>8)` term breaks
// 256-periodicity: without it, every byte at a 256-multiple (every slot start)
// would be 0 and the lookback check would be trivially satisfied; with it, the
// slot-start bytes are 0, 5, 10, 15 — distinct, so a mis-slotted read is caught.
// Reused to FILL the file and to PREDICT a looked-back byte's value.
fn expected_byte(pos: Int) -> u8 {
  let hi    = Floor::sshr::<Int>(pos, 8);
  let mixed = pos + hi * 5;
  let low   = Floor::band::<Int>(mixed, 255);
  low::u8
}

// Fill `buf`'s first 1000 bytes with the pattern, one byte per iteration (the
// cursor is a `let mut` register — the loop-carried-locals form).
fn fill(buf: Region) -> Unit {
  let mut i: Int = 0;
  while<1000> i < 1000 {
    Alloc::write::<u8>(buf, i::usize, expected_byte(i));
    mut i with i + 1;
  }
}

// Sum the first `n` bytes of `r` (the per-chunk checksum contribution). A clean
// single-cursor `let mut` loop; `n` never exceeds one slot (256).
fn checksum(r: Region, n: Int) -> Int {
  let mut acc: Int = 0;
  let mut k: Int = 0;
  while<256> k < n {
    let b = Floor::load::<u8>(Floor::address_at(r, k::usize));
    mut acc with acc + b::Int;
    mut k with k + 1;
  }
  acc
}

// Verify byte 0 of the way one rotation back still holds its pattern value —
// the previous chunk started at file offset `(idx - 1) * 256`. Returns the new
// `ok` (0 on a miss, else the incoming `ok` unchanged). Takes the varying wayward
// scalars (`ways`, `head`); the fixed geometry (256/4) rides as literals — the
// 5-word `Wayward` record never crosses a boundary (see Wayward.ckh).
fn verify_prev(ways: Region, head: usize, idx: Int, ok: Int) -> Int {
  let prev = Wayward::lookback(ways, 256::usize, 4::usize, head, 1::usize);
  let got  = Floor::load::<u8>(Floor::address_at(prev, 0::usize));
  let want = expected_byte((idx - 1) * 256);
  match got == want {
    true  -> ok
    false -> 0
  }
}

// The lookback gate: only from the 2nd chunk on (idx ≥ 1) is there a previous
// way to inspect.
fn check_lookback(ways: Region, head: usize, idx: Int, ok: Int) -> Int {
  match idx < 1 {
    true  -> ok
    false -> verify_prev(ways, head, idx, ok)
  }
}

// Fold one non-empty chunk into the control block: accumulate total + checksum,
// run the lookback check, advance the chunk index, and rotate the cursor (the
// stored `head` is `rotate`'s next cursor — it genuinely drives the rotation).
fn accumulate(ctl: Region, ways: Region, head: usize, cur: Region, n: Int) -> Int {
  let idx   = Floor::load::<Int>(Floor::address_at(ctl, 32::usize));
  let total = Floor::load::<Int>(Floor::address_at(ctl, 16::usize));
  let csum  = Floor::load::<Int>(Floor::address_at(ctl, 24::usize));
  let ok    = Floor::load::<Int>(Floor::address_at(ctl, 40::usize));
  let ok2      = check_lookback(ways, head, idx, ok);
  let new_head = Wayward::rotate(head, 4::usize);
  Floor::store::<Int>(Floor::address_at(ctl, 16::usize), total + n);
  Floor::store::<Int>(Floor::address_at(ctl, 24::usize), csum + checksum(cur, n));
  Floor::store::<Int>(Floor::address_at(ctl, 40::usize), ok2);
  Floor::store::<Int>(Floor::address_at(ctl, 32::usize), idx + 1);
  Floor::store::<usize>(Floor::address_at(ctl, 8::usize), new_head);
  0
}

// One streamed chunk: return the next EOF flag — 1 if the read was empty (EOF),
// else 0 after folding the chunk in. A VALUE-returning match (the eof word), so
// the merge carries a real Int rather than Unit.
fn step(ctl: Region, ways: Region, head: usize, cur: Region, n: Int) -> Int {
  match n == 0 {
    true  -> 1
    false -> accumulate(ctl, ways, head, cur, n)
  }
}

// The stream loop: bounded (5 reads for a 1000-byte file — 4 data + 1 EOF —
// well under 8). Each pass builds the `Wayward` at the stored head (the record
// literal, projected here — never passed on), reads the current way, slots the
// next chunk in, folds it in, and stores the fresh EOF flag (0 keeps looping;
// 1 stops at the next condition check).
fn stream(fd: i64, ways: Region, ctl: Region) -> Unit {
  while<8> Floor::load::<Int>(Floor::address_at(ctl, 0::usize)) == 0 {
    let head = Floor::load::<usize>(Floor::address_at(ctl, 8::usize));
    let w    = Wayward { region: ways, slot_size: 256::usize, slot_count: 4::usize, head: head };
    let cur  = Wayward::current(w.region, w.slot_size, w.head);
    let n    = Floor::read_bytes(fd, cur, 256);
    let eof  = step(ctl, ways, head, cur, n);
    Floor::store::<Int>(Floor::address_at(ctl, 0::usize), eof);
  }
}

// The verdict — distinct exit codes per failure class, 42 iff all four hold.
fn verdict(ctl: Region) -> Int {
  let eof   = Floor::load::<Int>(Floor::address_at(ctl, 0::usize));
  let total = Floor::load::<Int>(Floor::address_at(ctl, 16::usize));
  let csum  = Floor::load::<Int>(Floor::address_at(ctl, 24::usize));
  let ok    = Floor::load::<Int>(Floor::address_at(ctl, 40::usize));
  match total == 1000 {
    false -> 10
    true  -> match eof == 1 {
      false -> 11
      true  -> match ok == 1 {
        false -> 12
        true  -> match csum == 128196 {
          false -> 13
          true  -> 42
        }
      }
    }
  }
}

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  let buf    = Alloc::slice(region, 0::usize, 1000::usize);
  fill(buf);

  let fd_w = Floor::openat(-100, "wayward.dat\0"::String, 577, 420);
  Floor::write_bytes(fd_w, buf, 1000);
  Floor::close(fd_w);

  let ways = Alloc::os_acquire(65536::usize);
  let ctl  = Alloc::os_acquire(64::usize);
  Floor::store::<usize>(Floor::address_at(ctl, 8::usize), 0::usize);
  Floor::store::<Int>(Floor::address_at(ctl, 40::usize), 1);

  let fd_r = Floor::openat(-100, "wayward.dat\0"::String, 0, 0);
  stream(fd_r, ways, ctl);
  Floor::close(fd_r);

  verdict(ctl)
}
