# Run — generic_id

Carried over from the retired `generic_id_run.rs`, which asserted this by hand.

The **LC6** gate (`docs/lowering.md` §4, monomorphization): a freestanding
`-> Int` `fn main` calls ONE generic template (`fn pick<T>(x: T) -> T`) at
TWO manifest instantiations — `pick::<Int>(40)` and
`pick::<Suit>(Suit::Spades)` (a bare-variant union, whose value is the
immediate P2.3 tag word) — and each call site targets its own stamped
copy. Instantiation is manifest-only (plan.md §5): the turbofish is THE
pin; arguments never pin (the E0706 precedent, generalized in this slice).

One fixture, exiting **42**:

- `generic_id` — `pick::<Int>(40)` + (`match` over `pick::<Suit>(Spades)`
→ 2) = 42. A wrong stamp would return the wrong word (the Int copy fed
the Suit call would exit 41 or mis-match the tag); a shared stamp could
not satisfy both signatures.

Stamped copies are ordinary local functions (no new runtime), so the
freestanding "Done when" properties mirror `match_payload_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
