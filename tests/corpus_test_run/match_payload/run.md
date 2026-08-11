# Run — match_payload

Carried over from the retired `match_payload_run.rs`, which asserted this by hand.

The **LC5** gate (`docs/lowering.md` §4, `plan_snake.md`'s Rung-0 `match_payload`
stone): a freestanding `-> Int` `fn main` **constructs a payload variant**
(`Maybe::Some(42)`) and **destructures it in a payload `match`**
(`Maybe::Some(x) -> x`), the whole chain desugared **in the pass** as a
TAGGED RECORD through the existing LC3 primitives — `FrameAlloc(union
size)` + `Store` tag + `Store` payload for the construction; a tag `Load`
at offset 0 + `ScalarOp::Eq` `Branch` for the arm test; a payload-slot `Load`
into the binder for the destructure. No new layout primitive: variants ARE
records, `data` is sugar.

One fixture, exiting **42**:

- `match_payload` — `match Maybe::Some(42) { Maybe::Some(x) -> x
Maybe::None -> 0 }`. The union is MIXED (one payload-carrying variant),
so BOTH arms take the tagged-record repr: the bare `Maybe::None` arm
loads the tag off the frame too (the repr is per-UNION, never
per-variant); the all-bare corpus unions (`match_variant` /
`match_guard`) keep their immediate one-word tag repr bit-for-bit.

Payload unions stay frame-placed (no alloc symbol), so the freestanding
"Done when" properties mirror `with_update_run.rs`: empty NEEDED, empty
`nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe and
leak-free.

```run
exit: 42
```
