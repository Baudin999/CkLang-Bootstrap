# Run — union_copy

Carried over from the retired `union_copy_run.rs`, which asserted this by hand.

The **`MA2a` union-ABI copy** gate (plan row 14b, first half — the LC5
call-boundary scope-out CLOSED): a mixed-union value crosses a user-fn
call boundary BY COPY in both directions — the arg copies into a fresh
caller-side frame the callee owns; the return copies into the ARENA (the
caller-outliving space; the callee frame dies at return). Messages ARE
payload variants — this is send-is-serialize's semantic precursor.

One fixture, exiting **42**:

- `union_copy` — `bump(Maybe::Some(40))`: construct at the caller, pass
(copy), match + reconstruct in the callee, return (arena copy), match
at the caller → 40 + 2.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
