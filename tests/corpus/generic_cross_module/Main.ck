// generic_cross_module — the L6 cross-module monomorphization stone.
//
// A GENERIC `fn` declared in one module (`Helper`) and pinned with a concrete
// turbofish from ANOTHER module (`Main`) must monomorphize across the module
// boundary. Before L6 the cross-module lowering path passed an EMPTY
// `GenericStamps` (and the same-module discovery ERRORED on any stamp whose
// template lived elsewhere: "a generic fn instantiated from another module is
// outside LC6's frame"), so an app could not pin a stdlib/foreign-module
// generic at all — the exact wall the traits slice (Prelude.ck impls called
// from apps) hits first.
//
// L6 threads the real, compile-wide `MonoTable` into the cross-module fixpoint:
// a stamp minted while lowering `fn main` is recognized when `Helper`'s module
// lowers it, the template body is emitted under the minted id with its type
// arguments substituted, and the body's OWN generic calls stamp through the
// same registry (so `wrap`'s `identity::<T>` threads cross-module too).
//
// Discriminating, freestanding, exiting **42**:
//
//   Helper::identity::<Int>(21) — a straight cross-module stamp: 21.
//   Helper::wrap::<Int>(21)     — a symbolic `::<T>` pin threaded into a second
//                                 cross-module generic call: 21.
//
// 21 + 21 = 42 proves both cross-module stamps ran and returned the right word;
// a dropped stamp would dangle the symbol (link failure) and a mis-stamp would
// flip the exit. Gated by `ck_driver/tests/generic_cross_module_run.rs`.

mod Main

fn main() -> Int {
  Helper::identity::<Int>(21) + Helper::wrap::<Int>(21)
}
