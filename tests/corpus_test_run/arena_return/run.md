# Run — arena_return

Carried over from the retired `arena_return_run.rs`, which asserted this by hand.

The **Alloc Arena return-area** gate: the 3-word `Arena` record now crosses a
`fn` boundary BY VALUE. `Alloc::arena_over` / `Alloc::reset` each return an
`Arena` (`{ region: (offset, size), cursor }` — three words, one past the
2-register `SysV` budget), dead code before the return-area convention this
slice adds; now they ride back through a caller-allocated result frame.

One fixture, exiting **42**:

- `arena_return` — `os_acquire` → `slice` → `arena_over` (3-word return) →
`reset` (3-word return, cursor → 0) → two distinct words written at the
arena's base and one bump-step on (addressed through the returned arena's
`(region, cursor)` fields) → read back → `os_release`; 11 + 31 = 42 only if
both 3-word returns crossed intact and reset rewound the cursor. (`alloc`'s
named-tuple return awaits the separate named-tuple slice; writes go through
the reset arena to sidestep a separate pre-existing record-copy bug —
`address_at` reads only `region.offset` + `cursor`, both of which survive.)

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
