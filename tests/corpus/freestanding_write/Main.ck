// freestanding_write — the FS2 vehicle (stdlib.md §8, Phase FS-2).
//
// The first freestanding program that DOES something observable: a bare
// `-> Unit` `fn main` that writes a static string literal to stdout (fd 1) via a
// compiler-emitted `write`(1) syscall — no libc, no Rust std, no `ck_rt`. The
// call `Floor::write_bytes(1, ptr, len)` (over the String's ABI words via
// `Bytes::of_str`/`str_len`) lowers to `call ck_syscall(1, 1 /*fd*/, ptr, len)`,
// where the literal's bytes live in rodata and `(ptr, len)` are its address and
// compile-time byte length. `ck_syscall` is the hand-asm trampoline (crt/ck_start.s)
// linked from `ck_start.o`; `_start` forwards `ck_entry`'s 0 return as exit 0.
//
// Resolves against the LIVE freestanding stdlib (tests/corpus/stdlib), whose
// `Floor.ck` carries the `write` syscall leaf. Gated by
// `ck_driver/tests/freestanding_write_run.rs`.

mod Main

fn main() -> Unit {
  let out_len = Bytes::str_len("ck writes\n"::<String>);
  Floor::write_bytes(1::<i64>, Bytes::of_str("ck writes\n"::<String>), out_len::<i64>)
}
