// freestanding_mem — the FS4 vehicle (stdlib.md §8, Phase FS-3, the Memory floor).
//
// A freestanding `-> Int` `fn main` that mmaps a region, STORES then LOADS a
// value through the machine-op leaves, and munmaps — no libc, no Rust std, no
// `ck_rt`. The loaded value IS the process exit code (the crt `_start` forwards
// `ck_entry`'s `i64` return to `exit_group`), so `exit code == 42` proves the
// store/load round-trip really crossed memory.
//
// The round-trip holds the region as an S1 fn PARAMETER (`r: Region`) — no `let`
// (R2): both `handle_at(r, 0)` recomputations resolve to the SAME address, so the
// store and the load hit the same word. The machine-op leaves lower to single
// Cranelift ops (`Floor::handle_at` → `iadd`, `store`/`load` → `store`/`load`);
// `Alloc::os_acquire` → `mmap`(9) and `Alloc::os_release` → `munmap`(11) via the
// hand-asm `ck_syscall` trampoline (custom marshalling: anon private rw).
//
// The leading `os_release(os_acquire(64), 64)` statement exercises `munmap`
// honestly without `let`: acquire then release a throwaway region — if munmap
// faulted, control would never reach the tail and the exit code would not be 42.
// (Loading a value across a munmap — release-after-observe — needs `let`/R2.)
//
// Resolves against the LIVE freestanding stdlib (tests/corpus/stdlib), which
// ships `Memory.ck`/`Memory.ckh`. Gated by
// `ck_driver/tests/freestanding_mem_run.rs`.

mod Main

fn roundtrip(r: Region) -> Int {
  Floor::store::<Int>(Floor::handle_at(r, 0::<u64>), 42);
  Floor::load::<Int>(Floor::handle_at(r, 0::<u64>))
}

fn main() -> Int {
  Alloc::os_release(Alloc::os_acquire(64::<usize>));
  roundtrip(Alloc::os_acquire(64::<usize>))
}
