mod Main

// The sum of 1 to n. Each level waits for the level below to add n to its answer.
fn rec<100> sum_down(n: Int) -> Int = if n <= 0 { 0 } else { n + sum_down(n - 1) }

// 1 + 2 + ... + 8 is 36, and 6 more is 42.
// returns: 42
fn main() -> Int = sum_down(8) + 6
