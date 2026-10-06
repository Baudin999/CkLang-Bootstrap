# Run — wide_return

Carried over from the retired `wide_return_run.rs`, which asserted this by hand.

The **return-area by-value return** gate (the word-list ABI loses its
ceiling): a `fn` RETURNS a POD `record` whose flattened word sequence is
WIDER than the `SysV` register-return budget (five `Int` words > 2), so it can
never ride back in `rax:rdx`. The caller stack-allocates a result frame and
passes its pointer as a hidden leading argument; the callee stores the five
field words through it and returns void; the caller binds the same frame as
the returned record. Selection is on the flattened word COUNT, never a type
name.

One fixture, exiting **42**:

- `wide_return` — `build(2)` returns `Five { a:3, b:5, c:7, d:11, e:16 }` by
value through the return area; main checks the bracketing fields (a, e) and
sums all five → 3 + 5 + 7 + 11 + 16 = 42. A dropped word or under-sized
return area flips the exit off 42.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
