# Run — floor_arith

Carried over from the retired `floor_arith_run.rs`, which asserted this by hand.

The **Stage A floor-emitter** gate: a freestanding `-> Int` `fn main` that
CALLS the live `Floor.*` scalar leaves directly, proving the format-driven
emitter (`ck_codegen::format`) lowers a `Floor.<op>` call to its verbatim
Cranelift instruction — `Floor::iadd` → `iadd`, `imul` → `imul`, `isub` →
`isub`, `ineg` → `ineg`.

Since Stage A rewired intrinsics off the SOURCE-NAMED opcode, a `Floor.<fn>`
call resolves to the fn's registered `(Floor, <opcode>)` — read from its
`= intrinsic.<opcode>(args)` body — and codegen selects the Cranelift format
strategy from that opcode. `int_convert`/`u8_roundtrip` exercised the OLD
`Memory::*` machine-op tier; this fixture is the first to call the new live
`Floor` unit's leaves.

Freestanding "Done when" properties mirror `int_convert_run.rs`: exit 42
(`iadd(20, 22)` plus a `isub`/`ineg` net-zero proof term), empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
