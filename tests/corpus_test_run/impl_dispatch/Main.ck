// impl_dispatch — the FIRST runtime `impl` stone (T-1b: the impl-body
// pipeline). A trait method with a REAL body, resolved by the operand types to
// its one `impl`, called through method-call sugar, and EXECUTED in a compiled
// freestanding binary — proving an impl method now joins the ordinary FnId
// spine (resolved → typechecked → lowered → emitted), not the old
// `MethodCall → Unsupported` dead-end.
//
// `record Money` is an ordinary value type (a single `Int` field). `Total<T>`
// is a two-operand trait whose method returns a concrete `Int`; `impl
// Total<Money>` writes the real body over the `Floor.iadd` leaf, reading each
// operand's `.value` field. The call `x.total(y)` is method-call sugar,
// data-last: it desugars to `Total::total(y, x)` — arguments then receiver —
// so with `x = 20`, `y = 22` the body computes `iadd(y.value, x.value) =
// iadd(22, 20) = 42`. `-> Int` main forwards that value to `exit_group`, so
// **exit code == 42** proves the impl method's body really ran.
//
// The operands are pinned to `i64` for the `Floor.iadd` leaf (the same
// universal-pin discipline `floor_arith` uses); `Int` is `i64`, so `.value`
// flows straight in. Gated by `ck_driver/tests/impl_dispatch_run.rs`.

mod Main

record Money {
  value: Int,
}

trait Total<T> {
  fn total(a: T, b: T) -> Int
}

impl Total<Money> {
  fn total(a: Money, b: Money) -> Int = Floor::iadd::<i64>(a.value, b.value)
}

fn main() -> Int {
  let x = Money { value: 20 };
  let y = Money { value: 22 };
  x.total(y)
}
