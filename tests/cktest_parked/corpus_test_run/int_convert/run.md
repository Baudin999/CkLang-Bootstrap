# Run — int_convert

Carried over from the retired `int_convert_run.rs`, which asserted this by hand.

The **B1 integer width-conversion** gate (`plan_values.md` §3b/§10 Phase B):
the value turbofish `expr::<T>` — the universal pin on a value — narrows an
integer (`Int -> u8` via Cranelift `ireduce`) and widens one (`u8 -> Int`
via `uextend`, `i8 -> Int` via `sextend`) at the **primitive-op tier** — NOT
a floor leaf, so the ISA row-set is unchanged. It rides the SAME generic
`ScalarConvert` node the float family uses (A4) — B1 added only the new
`LeafRepr` integer tags plus the integer arm of `apply_scalar_convert`, no
new node kinds and no new codegen functions. The pin uses the canonical
**lowercase** scalar spelling (`::<u8>` / `::<i8>`; A4c).

One fixture, exiting **42**:

- `int_convert` — a gate that cannot pass trivially. It narrows `200` to a
byte and widens it back to `200`. It once narrowed `511` and read the low
byte, `255`; since V5 a run-time narrow refuses a value its target does not
hold, and that program raises `IntegerBound::Overflow` (cell
`a_run_time_narrowing_past_the_byte_raises`). It then reaches the SAME
`0xFF` byte both as an unsigned `u8` (`uextend` → 255) and a signed `i8`
(`sextend` → -1) and requires BOTH distinct results, so the zero-vs-sign
extend is proven distinct — one extend op cannot satisfy both. A same-width
`::<Int>` pin round-trips unchanged (identity fold). All four checks
complete the exit-42 chain; a wrong direction or a wrong extend breaks a
distinct check.

Freestanding "Done when" properties mirror `float_arith_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (integer widen/narrow is
native x86 — `movzx`/`movsx`/`mov` — with no Cranelift libcall), low KB.
Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
not `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe.

```run
exit: 42
```
