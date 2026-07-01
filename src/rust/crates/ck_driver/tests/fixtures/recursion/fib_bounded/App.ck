// FS5.2 fixture — a bound-declared self-recursion. `fn rec<10> fib` reserves
// N+1 = 11 stack frames; with one `Int` (8-byte) parameter the recursion-aware
// call-stack size is 8 × 11 = 88 bytes. The self-cycle (`fib` calls `fib`) is
// bound-declared, so the recursion-safety check passes with no diagnostic.
mod App

fn rec<10> fib(n: Int) -> Int {
  match n <= 1 {
    true -> n
    false -> fib(n - 1) + fib(n - 2)
  }
}
