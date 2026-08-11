# Run — coerce_postfix

Carried over from the retired `coerce_postfix_run.rs`, which asserted this by hand.

The **§1b postfix-coercion** gate (`plan_values_02.md` §1b): the letter-led
`<value>::Type` coercion surface folded onto a GENERAL postfix receiver —
not just a bare local (`x::T`, the path surface) or a literal (`8::T`), but
any completed postfix expression. The parser's postfix `::` arm wraps the
receiver in a `CoercionExpr`; the checker types the node at the target
(§1.4); and the Floor pass rides the SAME one `coerce` entry every other
surface uses — a scalar narrow is a single `ireduce`, an `Int -> usize`
identity retype a zero-instruction no-op. No new floor leaf, no per-receiver
codegen arm.

One fixture, exiting **42**:

- `coerce_postfix` — a gate that cannot pass trivially. `(300 + 211)::u8`
coerces a **parenthesized arithmetic** value and narrows it to the byte
`255` (`ireduce`; an identity fold would keep `511`, so `nback == 255` is
the load-bearing proof the conversion runs). `take((300 + 211)::usize)`
feeds the coercion into a **strict `usize` parameter** at the call site
(§1a strict-in) and round-trips to `511`. `src()::u8` coerces a **call
result** and narrows it to `255`. All three checks complete the exit-42
chain; a wrong direction or a dropped conversion breaks a distinct check.

Freestanding "Done when" properties mirror `int_convert_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (integer widen/narrow is
native x86 — `movzx`/`mov` — with no Cranelift libcall), low KB. Docker +
host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe.

```run
exit: 42
```
