// alloc_rw_cross_module — the cross-module `Alloc::read`/`Alloc::write` stone
// (debt #29). `Alloc::read<T>`/`Alloc::write<T>` are GENERIC stdlib fns
// (`Alloc.ck` — `Floor::load::<T>`/`store::<T>` over `Floor::handle_at`); an
// app pins them with a concrete turbofish from ANOTHER module (`Main`), so
// each call monomorphizes across the module boundary (the L6 cross-module
// path, landed in cbde9f9 — before it, an app could not pin a stdlib generic
// at all). `generic_cross_module` covers a bespoke `Helper` generic; this
// stone crosses the seam through the REAL stdlib memory surface.
//
// Discriminating, freestanding, exiting 42: acquire one region, `write::<Int>`
// two DISTINCT words at two DISTINCT offsets (29 at 0, 13 at 8), read them
// back with `read::<Int>`, and sum. 29 + 13 = 42 proves both cross-module
// stamps ran and round-tripped through the region: a dropped stamp dangles the
// symbol (link failure), an offset swap or a lost write flips the exit.
//
// `T = Int` is one machine word, so the `store`/`load` leaves inside the
// monomorphized `write`/`read` bodies stay within the one-word width law (a
// multi-word `T` is the E0743 refusal — `store_load_width.rs`). Gated by
// `ck_driver/tests/alloc_rw_cross_module_run.rs`.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(64::<usize>);
  Alloc::write::<Int>(region, 0::<usize>, 29);
  Alloc::write::<Int>(region, 8::<usize>, 13);
  let a = Alloc::read::<Int>(region, 0::<usize>);
  let b = Alloc::read::<Int>(region, 8::<usize>);
  Alloc::os_release(region);
  a + b
}
