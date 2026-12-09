mod Main

// The sum of 1 to n, carried in acc. The self-call is the last thing the function does: nothing waits for its answer.
fn rec<100> sum_to(n: Int, acc: Int) -> Int = if n <= 0 { acc } else { sum_to(n - 1, acc + n) }

// 1 + 2 + ... + 8 is 36, and 6 more is 42.
// returns: 42
fn main() -> Int = sum_to(8, 6)
