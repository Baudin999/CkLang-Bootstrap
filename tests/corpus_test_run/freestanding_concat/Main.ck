// freestanding_concat — the FS5-Arena vehicle (stdlib.md §8): the FIRST
// runtime String construction in a freestanding binary.
//
// A `-> Unit` `fn main` concatenates two literals AT RUNTIME (`let s = "Hi, "
// + "ck";` — the LC4 byte-copy desugaring needs a fresh arena block for the
// result) and writes the built String to stdout. Before FS5-Arena this shape
// was impossible freestanding: the concat's `Alloc` bottomed out in the Rust
// `ck_rt_alloc` leaf (a libc-linked symbol). Now the allocation lowers to an
// ordinary `Call` on the CkLang `Arena::alloc` (the live stdlib's Arena.ck —
// a bump allocator over `Alloc::os_acquire`), and the entry wrapper installs
// the arena (`Arena::install()` → mmap + header stores) before the body runs.
//
// No libc, no Rust std, no `ck_rt`: the binary's only asm is the `ck_syscall`
// trampoline. Gated by `ck_driver/tests/freestanding_concat_run.rs` — prints
// `Hi, ck`, exits 0, empty NEEDED, `nm -u` empty, no `ck_rt` symbols.

mod Main

fn main() -> Unit {
  let s: String = "Hi, " ++ "ck";
  let out_len = Bytes::str_len(s);
  Floor::write_bytes(1::i64, Bytes::of_str(s), out_len::i64);
}
