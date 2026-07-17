// freestanding_mem — the FS4 vehicle (stdlib.md §8, Phase FS-3, the Memory floor).
//
// A freestanding `-> Int` `fn main` that mmaps a region, STORES then LOADS a
// value through the machine-op leaves, and munmaps — no libc, no Rust std, no
// `ck_rt`. The loaded value IS the process exit code (the crt `_start` forwards
// `ck_entry`'s `i64` return to `exit_group`), so `exit code == 42` proves the
// store/load round-trip really crossed memory.
//
// HONEST cross-mmap round-trip (alloc slice): the store and the load are SPLIT
// into two fns, `put` and `get`, each taking the region BY VALUE and recomputing
// `Floor::handle_at(r, 4096)` in its OWN frame. Under the dropped-base bug
// (handle_at = &frame + at) `put` and `get` would address two DIFFERENT stack
// frames, so `get` would read an uninitialized word — not 42. Only a `handle_at`
// that reads `r.offset` makes both resolve to the SAME mmap address, so exit 42
// is a genuine store→load crossing of the mmapped region and NOT a
// write-then-read-same-frame coincidence. The non-zero 4096 offset also proves
// the offset is added on top of `r.offset`. (No `let` in the hot path — R2.)
//
// The machine-op leaves lower to single Cranelift ops (`Floor::handle_at` →
// `iadd` of `r.offset` and the offset, `store`/`load` → `store`/`load`);
// `Alloc::os_acquire` → `mmap`(9) and `Alloc::os_release` → `munmap`(11) via the
// hand-asm `ck_syscall` trampoline (custom marshalling: anon private rw).
//
// The leading `os_release(os_acquire(64))` statement exercises `munmap` honestly
// without `let`: acquire then release a throwaway region — if munmap faulted,
// control would never reach the tail and the exit code would not be 42.
//
// Resolves against the LIVE freestanding stdlib (tests/corpus/stdlib). Gated by
// `ck_driver/tests/freestanding_mem_run.rs`.

mod Main

fn put(r: Region) -> Unit = Floor::store::<Int>(Floor::handle_at(r, 4096::<usize>), 42)

fn get(r: Region) -> Int  = Floor::load::<Int>(Floor::handle_at(r, 4096::<usize>))

fn roundtrip(r: Region) -> Int {
  put(r);
  get(r)
}

fn main() -> Int {
  Alloc::os_release(Alloc::os_acquire(64::<usize>));
  roundtrip(Alloc::os_acquire(65536::<usize>))
}
