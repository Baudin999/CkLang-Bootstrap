# Run — generic_thread

Carried over from the retired `generic_thread_run.rs`, which asserted this by hand.

The **F5b** gate (root cause D — the symbolic generic pin): a freestanding
`-> Int` `fn main` calls a generic template that threads its OWN type
parameter into a second generic call via a symbolic turbofish
(`fn wrap<T>(v: T) -> T = identity::<T>(v)` — the `Alloc::read<T> =
Floor::load::<T>(…)` shape, minus the memory). `generic_id` covers only
CONCRETE pins (`pick::<Int>`), which is exactly why the symbolic-threading
bug shipped: the return-type substitution erased a `Var` endpoint back to
the fresh var, so `wrap`'s tail typed at a stray var and fired a spurious
E0722. The fix makes the substitution uniform over concrete and symbolic
pins; this stone locks it end-to-end.

One fixture, exiting **42**:

- `generic_thread` — `identity::<Int>(21)` (a concrete pin) +
`wrap::<Int>(21)` (a symbolic pin threaded through a second generic call)
= 42. Before the fix this app would not compile at all (E0722); a wrong
stamp would return the wrong word.

Stamped copies are ordinary local functions (no new runtime), so the
freestanding "Done when" properties mirror `generic_id_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
