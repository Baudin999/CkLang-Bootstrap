// CONDEMNED — IST scaffolding, never SOLL (#49, #52). A bump allocator with a
// runtime cursor, a 65536-byte magic capacity, "growth/chaining is a later
// slice", and an OOM raise as the mechanism: every one of these is a §1 STOP
// tell. Placement is compile-time by the record law (#51 r3); the runtime
// never allocates (MANDATORY RULE, #17). This unit never promotes — it dies
// in staging at #49's endpoint. Retirement: plan_determinism.md · the
// placement family. Do not build on it.
//
// Arena — impl: the `fn main` bump allocator over the Memory floor (FS5-Arena).
// Public surface + prose in Arena.ckh. Ordinary CkLang — records of words in an
// mmap'd region, `Floor::{load,store,address_at}` machine ops, and a REAL LC10
// `Panic::raise` on exhaustion — the proof the allocator is not a native
// runtime library. The compiler's `Alloc` primitive lowers to `Arena::alloc`
// on the freestanding path (the lowering.md §4 seam, closed at FS5-Arena);
// `Arena::install` is called once by the entry wrapper before the body runs.
//
// Region layout (one fixed 65536-byte region, bounded-everything's honest
// bootstrap shape — growth/chaining is a later slice):
//   word 0 (offset 0): cursor   — byte offset of the next free byte (starts 16)
//   word 1 (offset 8): capacity — the region's total byte size
//   bytes 16..capacity: the bump space

mod Arena

trait Error { hint: String }

data OutOfMemory composes Error {
  Exhausted
}

// Acquire the one fixed region and initialize its header: the cursor starts
// just past the two header words, the capacity is the region size. The entry
// wrapper installs the returned base as the current arena (the single-actor
// interim cell; the FS7a supervisor will own a per-actor arena instead).
fn install() -> Region {
  let region = Alloc::os_acquire(65536::usize);
  Floor::store::<usize>(Floor::address_at(region, 0::usize), 16::usize);
  Floor::store::<usize>(Floor::address_at(region, 8::usize), 65536::usize);
  region
}

// Bump `bytes` out of the arena at `arena` (the installed region base): load
// the header, check the bound, and either raise the catastrophic OOM path — a
// REAL raise through the LC10 machinery, observed at the entry boundary — or
// advance the cursor and hand back the carved block's address.
fn alloc(arena: Region, bytes: usize) -> Address effect Panic {
  let cursor = Floor::load::<usize>(Floor::address_at(arena, 0::usize));
  let capacity = Floor::load::<usize>(Floor::address_at(arena, 8::usize));
  match cursor + bytes > capacity {
    true  -> Panic::raise(OutOfMemory::Exhausted, "the bump arena's fixed 65536-byte region is exhausted; the allocation does not fit")
    false -> bump(arena, cursor, bytes)
  }
}

// The happy path's advance: store the new cursor, return the old cursor's
// address — the freshly carved block.
fn bump(arena: Region, cursor: usize, bytes: usize) -> Address {
  Floor::store::<usize>(Floor::address_at(arena, 0::usize), cursor + bytes);
  Floor::address_at(arena, cursor)
}
