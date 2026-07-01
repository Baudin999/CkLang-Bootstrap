// FS5.2 fixture — a self-recursion with NO `rec<N>` bound. The `fib` self-cycle
// declares no depth, so the recursion-safety check rejects it with E0901.
mod App

fn fib(n: Int) -> Int {
  match n <= 1 {
    true -> n
    false -> fib(n - 1) + fib(n - 2)
  }
}
