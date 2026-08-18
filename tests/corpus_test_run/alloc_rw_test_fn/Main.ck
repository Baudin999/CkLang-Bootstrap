// alloc_rw_test_fn — the test-path generic-stamps gate (slice w2-testgen): a
// `test fn` acquires an OS region and round-trips a byte through the GENERIC
// `Alloc::write::<u8>` / `Alloc::read::<u8>` — the typed multi-word persistence
// doorway over the `Floor::store`/`load` leaves (Alloc.ck). Before this slice a
// generic call in a `test fn` body lowered without a monomorphization stamp and
// died in codegen ("unsupported Floor IR form"); the same code under `fn main`
// worked. This app proves the test-fn body now stamps generic calls exactly as
// a fn-main body does — one mechanism, no divergent test path.
//
// `Alloc::os_acquire` (a `Region` record over the `Floor::mmap` leaf) is bound
// with `let`, then the byte is written and read back at offset 0 and asserted
// equal — `Assert::equal(a, b, hint)` desugars to `check(a == b)` (`u8 == u8`
// → `icmp`, P2.5-scalar). The region is released.
//
// `actor Main` is the corpus convention; `ckc test` runs the `test fn`, not the
// actor. Gated by `ck_driver/tests/alloc_rw_test_fn_run.rs`.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

test fn a_byte_round_trips_through_generic_alloc() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  Alloc::write::<u8>(region, 0::usize, 42::u8);
  Assert::equal(Alloc::read::<u8>(region, 0::usize), 42::u8, "byte round-trips through generic Alloc read/write");
  Alloc::os_release(region);
}
