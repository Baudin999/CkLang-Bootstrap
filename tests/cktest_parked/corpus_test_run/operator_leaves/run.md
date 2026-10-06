# Run — operator_leaves

Carried over from the retired `operator_leaves_run.rs`, which asserted this by hand.

The **`plan_operators.md` §7 positive conformance matrix** gate, reached
THROUGH THE OPERATOR GLYPHS (`a / b`, `a % b`, `a < b`, `a >> n`, `a ^ b`,
`a + b`) — never a qualified `Trait::method` call, unlike
`qualified_trait_call_run`/`int_float_add_run`. Each check is a signed/
unsigned pair whose bit pattern DISCRIMINATES the leaf: `sdiv` vs `udiv`,
`srem` vs `urem`, `slt` vs `ult`, `sshr` vs `ushr`, plus `bxor` and the
heterogeneous `i8 + f32 -> fadd` delegation, this time through `+` itself.

Also closes tracked debt #51 (`plan_route_parsing.md`, `handoff.md` #51):
`%`/`/` are now exercised end-to-end through the operators with exit-code
verification, not merely trait-dispatched in isolation.

Exit 42 iff all ten checks hold (a distinct 1..10 code pins the first
failure). "Done when" freestanding properties mirror `int_float_add_run.rs`
(empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB). Docker +
host binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
