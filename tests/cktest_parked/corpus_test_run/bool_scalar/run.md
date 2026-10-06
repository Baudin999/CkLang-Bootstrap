# Run — bool_scalar

Carried over from the retired `bool_scalar_run.rs`, which asserted this by hand.

The **B4 Bool-scalar** gate (`plan_values.md` §2/§10 Phase B): `Bool` is a
first-class scalar VALUE TYPE — a `true`/`false` LITERAL lowers (it used to
hit `ExprKind::Unsupported`) and a Bool crosses a `fn` boundary byte-exact,
riding the ONE generic scalar tier (the `Bool` leaf's 8-bit unsigned repr over the 1-byte
`I8` truth word, no per-type arm, no new floor leaf; the ISA row-set stays
23). `Bool` offers `==`/`!=` (an unsigned `icmp` over the truth word) and NO
arithmetic; logical `&&`/`||`/`!` are the bitwise slice's (B6) short-circuit
concern. A truth value is one `I8` word (∈ {0, 1}).

One fixture, exiting **42**:

- `bool_scalar` — constructs `true`/`false` literals; proves `==` (over two
independent `true`s and two independent `false`s) and `!=` (`true != false`)
over the truth word; and crosses a `fn` boundary both ways — `id(b: Bool) ->
Bool` (param + return) and `yes()`/`no() -> Bool` (a fn returning a Bool
literal). Each result proven against an independently-sourced value by a
full-width `==` in a `match` (exit codes truncate to 8 bits), all six true
completing the exit-42 chain; mutating one bool operand flips a distinct
non-42 exit.

Freestanding "Done when" properties mirror `u8_fn_cross_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols (the bool ops are pure native Cranelift
`iconst`/`icmp` — no libcall), low KB. Docker + host binutils (`readelf`,
`nm`) are hard requirements, so this is not `#[ignore]`d; a process-unique
work name plus a `Drop` guard keep it parallel-safe and leak-free.

```run
exit: 42
```
