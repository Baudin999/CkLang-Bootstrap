// arena_oom — the FS5-Arena OOM stone: exhausting the fixed bump region fires
// a REAL raise through the LC10 machinery, observed at the entry boundary.
//
// The live stdlib's `Arena.ck` installs ONE fixed 65536-byte region
// (bounded-everything's honest bootstrap: no growth, raise on exhaust). Each
// `let` below doubles a runtime-built String — allocation k carves 16·2^k
// bytes — so the 12th doubling asks for more than the region holds and
// `Arena::alloc` raises `OutOfMemory::Exhausted`. `main` installs no `trap`,
// so the pending raise propagates past every frame to the freestanding entry
// boundary, which reports `<error>: <hint>` on STDERR and exits 101 — the
// LC10 crash shape, never a silent exit 0 and never a wild pointer write
// (the raising alloc's continuation is the pass's dead block).
//
// (A `trap`-converts-OOM shape is NOT reachable today: the compiler-emitted
// alloc's post-call check propagates like any may-raise call, but no gated
// fixture traps it — the untrapped crash is THE asserted shape.)
//
// Gated by `ck_driver/tests/arena_oom_run.rs` — exit 101, stderr names
// `OutOfMemory`, the tail `Floor::write_bytes` never runs (no stdout).

mod Main

fn main() -> Unit {
  let s0 = "0123456789abcdef";
  let s1 = s0 ++ s0;
  let s2 = s1 ++ s1;
  let s3 = s2 ++ s2;
  let s4 = s3 ++ s3;
  let s5 = s4 ++ s4;
  let s6 = s5 ++ s5;
  let s7 = s6 ++ s6;
  let s8 = s7 ++ s7;
  let s9 = s8 ++ s8;
  let s10 = s9 ++ s9;
  let s11 = s10 ++ s10;
  let s12 = s11 ++ s11;
  let out_len = Bytes::str_len(s12);
  Floor::write_bytes(1::i64, Bytes::of_str(s12), out_len::i64);
}
