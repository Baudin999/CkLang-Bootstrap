// alloc_roundtrip — the Alloc-surface stone: acquire ONE OS region, carve a
// sub-region by offset arithmetic, and round-trip seven DISTINCT-offset words
// through it via the typed load/store boundary, then release the region.
//
// The whole point is `Floor::address_at` (behind `Alloc::address`): an `Address` is
// `region.offset + at`, computed at the access boundary. Each `Alloc::address`
// call recomputes the handle in its OWN frame, so the store-side handle and the
// load-side handle at a given offset are only the SAME machine address if
// `address_at` reads `region.offset` from its `Region` argument. The dropped-base
// bug (address_at = &frame + at) gave each call a different stack frame, so the
// loads would read uninitialized words — never the pinned sum.
//
// Discriminating: seven distinct values 3+4+5+6+7+8+9 = 42 stored at offsets
// 0,8,…,48 and summed back. A collision (offset dropped) or a base drop (frame
// pointer) flips the exit off 42. Exercises `Alloc::os_acquire` (mmap),
// `Alloc::slice` (offset carving), `Alloc::address` (→ `Floor::address_at`),
// `Floor::store`/`Floor::load`, and `Alloc::os_release` (munmap).
//
// `Alloc::arena_over`/`Alloc::reset` (the 3-word `Arena` return) are now LIVE:
// the return-area convention carries a >2-word by-value return past the
// 2-register SysV budget (a caller-allocated result frame, a hidden leading
// pointer), exercised by `arena_return` (a sibling corpus tree). `Alloc::alloc`
// (a named-tuple `(| handle, arena |)` return) is now projectable too — the
// named-tuple projection landed (debt #38; exercised by `alloc_named_tuple`, a
// sibling corpus tree) — and `Alloc::read`/`write`'s cross-module
// generic-stamps hole is closed (per-stamp mem widths; debt #29). Neither is
// exercised BY THIS app (`roundtrip` sticks to typed `Floor::load`/`store` at
// hand-computed offsets); the three sibling corpus trees are each app's own
// discriminating proof.
//
// Gated by `ck_driver/tests/alloc_roundtrip_run.rs` (asserts freestanding).

mod Main

// Seven distinct-offset stores, then seven loads summed. `sub` is held BY VALUE
// as a parameter; every `Alloc::address(sub, off)` is a fresh call, so the round
// trip is honest — the store and load at each offset agree only if `address_at`
// reads `sub.offset`.
fn roundtrip(sub: Region) -> Int {
  Floor::store::<Int>(Alloc::address(sub, 0::usize),  3);
  Floor::store::<Int>(Alloc::address(sub, 8::usize),  4);
  Floor::store::<Int>(Alloc::address(sub, 16::usize), 5);
  Floor::store::<Int>(Alloc::address(sub, 24::usize), 6);
  Floor::store::<Int>(Alloc::address(sub, 32::usize), 7);
  Floor::store::<Int>(Alloc::address(sub, 40::usize), 8);
  Floor::store::<Int>(Alloc::address(sub, 48::usize), 9);
  ((((((Floor::load::<Int>(Alloc::address(sub, 0::usize))
    + Floor::load::<Int>(Alloc::address(sub, 8::usize)))
    + Floor::load::<Int>(Alloc::address(sub, 16::usize)))
    + Floor::load::<Int>(Alloc::address(sub, 24::usize)))
    + Floor::load::<Int>(Alloc::address(sub, 32::usize)))
    + Floor::load::<Int>(Alloc::address(sub, 40::usize)))
    + Floor::load::<Int>(Alloc::address(sub, 48::usize)))
}

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  let sub = Alloc::slice(region, 4096::usize, 4096::usize);
  let result = roundtrip(sub);
  Alloc::os_release(region);
  result
}
