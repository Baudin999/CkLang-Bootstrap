// The `List` roster fixture. `xs` is a BOUNDED `List<Int, 4>` state field, so
// the region law owes `handle + 4 x stride` (8 + 32 = 40) for it — but only if
// the sizing layout was handed the `List` nominal id. `List` is declared in the
// stdlib's `Types`, which this page does not import, so a per-module
// `scope.lookup("List")` misses it and the field sizes OPAQUE instead.
// Consumed by `tests/sizes_query.rs`, which asserts `ckc sizes` and the `--mem`
// query report the same bytes for it.

mod Main

actor Main {

  let mut xs: List<Int, 4> = [1, 2, 3, 4];

  fn spawn() -> Unit {
    report();
  }

  fn report() -> Unit effect Log {
    Log::info("xs");
  }
}
