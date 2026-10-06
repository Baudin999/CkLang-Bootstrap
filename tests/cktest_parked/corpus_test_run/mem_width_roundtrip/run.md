# Run — mem_width_roundtrip

Carried over from the retired `mem_width_roundtrip_run.rs`, which asserted this by hand.

The **scalar-repr collapse** width gate (debt #43): a `-> Int` `fn main`
stores then loads a `u16` AND a `u32` through an mmapped `Region` and exits
`42` iff BOTH widths round-trip EXACTLY — proving `Floor::load::<u16>` /
`::<u32>` (and the matching stores) actually lower and run at 2- and 4-byte
granularity. Before the collapse the FS4 width channel carried the 4-bucket
`ScalarKind` shim, which dropped every non-word / non-byte width to `None`
("unsupported Floor IR form"); the channel now carries the general
`ValueRepr::Scalar(LeafRepr)`, so codegen reads the exact Cranelift type off
the leaf repr.

The stored values expose truncation: `4000` (> a `u8`'s 255) and `300000`
(> a `u16`'s 65535), so a width-narrowed store/load would corrupt them and the
exit code would not be 42. The remaining assertions are the "Done when"
no-libc freestanding properties (empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB). Resolves against the **live** freestanding
stdlib (`tests/corpus/stdlib`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
