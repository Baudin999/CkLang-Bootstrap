// The `List` roster fixture for the recursion query. `walk` takes a BOUNDED
// `List<Int, 4>`, so its frame owes handle + 4 x stride = 40 bytes — but only
// if the sizing layout was handed the `List` nominal id. `List` is declared in
// the stdlib's `Types`, which this page does not import, so a per-module
// `scope.lookup("List")` misses it and the parameter sizes OPAQUE instead,
// which reports the whole chain UNBOUNDED. `rec<2>` reserves N+1 = 3 frames.
mod App

fn rec<2> walk(xs: List<Int, 4>, n: Int) -> Int {
  match n <= 0 {
    true -> 0
    false -> walk(xs, n - 1)
  }
}
