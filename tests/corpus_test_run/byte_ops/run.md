# Run — byte_ops

Carried over from the retired `byte_ops_run.rs`, which asserted this by hand.

The **`byte` leaf activation** gate: `byte` (`Floor.ck`'s `{ size: 8, signed:
false, float: false }` leaf, DISTINCT from `u8` though it shares the same
machine word) was declared but INERT — zero trait impls, zero corpus usage,
so no program could ever use it (the primitives-slice audit finding). This
runs the u8-mirrored coherence roster `Prelude.ck` now gives `byte`
(`Add`/`Sub`/`Mul`/`Div`/`Rem`/`Neg`/`Equals`/`Ord`/`BitAnd`/`BitOr`/`BitXor`/
`BitNot`/`Shl`/`Shr`) through REAL OPERATOR SYNTAX — never a direct `Floor::`
call — proving the operator desugars to the trait and the trait resolves to
the same `Floor::i*`/`u*`/`b*` leaf `u8` uses.

One fixture, exiting **42**: `byte_ops` chains eighteen non-trivial,
discriminating checks (`a = 12::byte`, `b = 5::byte` — no identity, no zero,
no accidental symmetry) — arithmetic, unary negate, equality, unsigned
ordering, bitwise, and shifts — each wired to flip the exit to its OWN
distinct non-42 code (1..18) on failure, so a broken row (e.g. `byte` falling
back to a signed leaf, or coherence picking the wrong impl) is discriminated,
never masked.

Freestanding "Done when" properties mirror `int_convert_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (pure scalar ops lower to
native Cranelift instructions, no libcall), low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
