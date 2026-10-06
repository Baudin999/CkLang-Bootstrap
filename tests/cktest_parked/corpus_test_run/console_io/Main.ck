// console_io — the runtime proof of `Stdio` + `effect Console`: a freestanding
// binary that writes to both descriptors, renders integers with no allocation,
// reads lines out of a SCRIPTED buffer, and reads standard input to its end.
//
// WHY THIS APP EXISTS. Before it, nothing in this repo ran a program that read
// fd 0 at all: `tests/corpus/ml_tictactoe` hand-writes a console and is
// size-pinned, never executed. So the reader was unproven at runtime, in a tree
// whose whole argument is that a claim exists as a runnable cell or it does not
// exist (Law 3).
//
// WHAT THE GATE CAN AND CANNOT SEE. `scripts/test-corpus-test-run.sh` runs every
// app with STDIN CLOSED (`ck_driver::container` hands the exec `Stdio::null`
// unless `--interactive`), so the fd-0 half is observed at ONE position: end of
// input. That is a real position and the one every reader has to get right, but
// it is not "reads bytes off a live descriptor" — the gate has no way to feed
// one, and this comment is here so nobody reads a green as more than it is.
//
// The SCRIPTED half is what covers the rest, and it is not a substitute — it is
// the same scanner over the same `ctl`. `Stdio::script` says "this buffer is
// already full and there is no more", so the loop walks a multi-line chunk,
// splits it, and hits end of input, with no descriptor anywhere. Both halves run
// here because they are different claims.
//
// Exit 42 iff every row holds; each failure has its OWN code (10..16) so a
// broken row is discriminated and never masked by another.

mod Main

fn main() -> Int effect Console {
  let region  = Alloc::os_acquire(8192::usize);
  let scratch = Alloc::slice(region, 0::usize, 64::usize);
  let ctl     = Alloc::slice(region, 64::usize, 40::usize);
  let buf     = Alloc::slice(region, 128::usize, 256::usize);
  let out     = Alloc::slice(region, 384::usize, 256::usize);
  let ctl2    = Alloc::slice(region, 640::usize, 40::usize);
  let buf2    = Alloc::slice(region, 704::usize, 256::usize);
  let out2    = Alloc::slice(region, 960::usize, 256::usize);

  // ── Output: the interface, then the direct surface, then both descriptors ──
  Console::line("console: ready"::String);
  Stdio::out("n="::String);
  Stdio::write_int(1::i64, scratch, 0 - 12345);
  Stdio::newline(1::i64);
  Stdio::out("b="::String);
  Stdio::write_byte(1::i64, scratch, 33::u8);
  Stdio::newline(1::i64);
  Console::err_line("console: on stderr"::String);

  // ── Scripted input: "ab\ncd\n" already in `buf`, no descriptor involved ──
  Bytes::put(buf, 0, 97::u8);
  Bytes::put(buf, 1, 98::u8);
  Bytes::put(buf, 2, 10::u8);
  Bytes::put(buf, 3, 99::u8);
  Bytes::put(buf, 4, 100::u8);
  Bytes::put(buf, 5, 10::u8);
  Stdio::script(ctl, 6, 64);

  let l1 = Stdio::read_line(ctl, buf, out);
  Stdio::out("1="::String);
  Stdio::write_region(1::i64, out, match l1 > 0 { true -> l1  false -> 0 });
  Stdio::newline(1::i64);
  let a0 = Bytes::at(out, 0)::Int;

  let l2 = Stdio::read_line(ctl, buf, out);
  Stdio::out("2="::String);
  Stdio::write_region(1::i64, out, match l2 > 0 { true -> l2  false -> 0 });
  Stdio::newline(1::i64);
  let c0 = Bytes::at(out, 0)::Int;

  let l3 = Stdio::read_line(ctl, buf, out);
  Stdio::out("3="::String);
  Stdio::write_int(1::i64, scratch, l3);
  Stdio::newline(1::i64);

  // ── Standard input, through the EFFECT, to its end (the gate closes fd 0) ──
  Stdio::prepare(ctl2, 256, 64);
  Console::read_line(ctl2, buf2, out2);
  let e = Stdio::last_len(ctl2);
  Stdio::out("stdin="::String);
  Stdio::write_int(1::i64, scratch, e);
  Stdio::newline(1::i64);

  let width = Stdio::int_into(scratch, 0 - 12345);

  Alloc::os_release(region);

  match l1 == 2 {
    false -> 10
    true  -> match a0 == 97 {
      false -> 11
      true  -> match l2 == 2 {
        false -> 12
        true  -> match c0 == 99 {
          false -> 13
          true  -> match l3 == (0 - 1) {
            false -> 14
            true  -> match e == (0 - 1) {
              false -> 15
              true  -> match width == 6 { false -> 16  true -> 42 }
            }
          }
        }
      }
    }
  }
}
