# Run — annotated_let

Carried over from the retired `annotated_let_run.rs`, which asserted this by hand.

The **annotated-`let` coercion** gate (`plan_values_02.md` §1.2–§1.5): an
annotation is the type of the VARIABLE (the slot), never of the initializer.
The literal keeps its self-type (§1.1) and the binding coerces the value into
the slot through the ONE value-level coercion — the same `ScalarConvert` the
coercion turbofish rides — so `let x: u8 = 1` defines a genuine 1-byte
binding, `let t: u8 = 255` holds the byte's top value, and a runtime source
narrows via a genuine runtime `ireduce`. A value the compiler knows must fit
its slot: `let t: u8 = 258` is E0764 since the owner ruling of 2026-09-29, so
this app no longer spells it (the refusal is the capability cell
`let_slot_refuses_a_known_value_that_does_not_fit`).
No pin channel, no per-type arm, no floor leaf.

One fixture, exiting **42**, using ONLY the annotated definition form (NO
turbofish anywhere — a green exit proves the SLOT does the coercing):

- `annotated_let` — defines `let x: u8 = 1`, `let n: i16 = 300`,
`let w: u32 = 70000`, `let c: Char = 'a'`, `let flag: Bool = true` (and
independent twins), proving each scalar family's slot receives its value at
the genuine width by a full-width `==` in a `match` (300 and 70000 exceed
a byte / a `u16`, so a mis-width would flip a check). The `u32`-slotted `w`
crosses `fn id32(v: u32) -> u32` (param + return, one 4-byte word; the
boundary itself coerces nothing — §1a). `let t: u8 = 255` proves the top
value fits (`(t)::Int == 255`), and `let m: u8 = big` proves the runtime `ireduce`
over a fn-crossed `Int` that the byte holds (200; a value past it raises
`IntegerBound::Overflow` since V5). All eight checks true complete the exit-42 chain;
mutating one operand flips a distinct non-42 exit.

Freestanding "Done when" properties mirror `char_scalar_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols (the scalar ops are pure native
Cranelift `iconst`/`icmp` — no libcall), low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe and
leak-free.

```run
exit: 42
```
