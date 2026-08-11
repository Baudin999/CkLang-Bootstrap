# Run — generic_cross_module

Carried over from the retired `generic_cross_module_run.rs`, which asserted this by hand.

The **L6 cross-module monomorphization** gate: a GENERIC `fn` declared in
one module (`Helper`) and pinned with a concrete turbofish from ANOTHER
module (`Main`) monomorphizes across the module boundary. `generic_thread`
covers this SAME-module (`identity`/`wrap` in `Main`); this stone crosses
the module seam — the exact wall the traits slice hits first (Prelude.ck
impls live in the stdlib and are called, pinned, from apps).

Before L6 the cross-module lowering path passed an EMPTY `GenericStamps`,
and same-module discovery ERRORED on any stamp whose template lived in
another module ("a generic fn instantiated from another module is outside
LC6's frame") — so an app could not pin a foreign-module generic at all. L6
threads the real, compile-wide `MonoTable` into the cross-module fixpoint:
a stamp minted while lowering `fn main` is recognized when the template's
module lowers it, the body is emitted under the minted id with its type
arguments substituted, and its OWN generic calls stamp through the same
registry (so `wrap`'s `identity::<T>` threads cross-module too).

One fixture, exiting **42**: `Helper::identity::<Int>(21)` (a straight
cross-module stamp) + `Helper::wrap::<Int>(21)` (a symbolic `::<T>` pin
threaded into a second cross-module generic call) = 42. Before the fix this
app would not compile at all; a dropped stamp dangles the symbol, a
mis-stamp flips the exit.

Stamped copies are ordinary local functions (no new runtime), so the
freestanding "Done when" properties mirror `generic_thread_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
