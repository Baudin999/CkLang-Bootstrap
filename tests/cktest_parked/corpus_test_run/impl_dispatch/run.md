# Run — impl_dispatch

Carried over from the retired `impl_dispatch_run.rs`, which asserted this by hand.

The **first runtime `impl` stone** (T-1b — the impl-body pipeline): a
freestanding `-> Int` `fn main` that calls a trait method with a REAL body,
resolved by the operand types to its one `impl` and EXECUTED in the compiled
binary — proving an impl method now joins the ordinary `FnId` spine
(resolved → typechecked → lowered → emitted), not the old
`MethodCall → Unsupported` dead-end.

The app (`tests/corpus/impl_dispatch`) declares `record Money { value: Int }`,
a two-operand trait `Total<T> { fn total(a: T, b: T) -> Int }`, and
`impl Total<Money>` whose body is `Floor::iadd(a.value, b.value)`. `fn main`
builds `x = Money { 20 }`, `y = Money { 22 }` and returns `x.total(y)`. The
call is method-call sugar, **data-last** — `Total::total(y, x)` — so the body
computes `iadd(y.value, x.value) = iadd(22, 20) = 42`, forwarded to
`exit_group`. **Exit code == 42** proves the impl method's body ran (a broken
dispatch, an unlowered impl body, or a dropped field read would change it).

Docker + host binutils are hard requirements (mirroring `floor_arith_run.rs`),
so this is not `#[ignore]`d; a process-unique work name plus a `Drop` guard
keep it parallel-safe.

```run
exit: 42
```
