mod Main

// Whether n is even, by walking down to 0 through two functions. Each function on the cycle carries its own bound,
// and odd carries none.
// refuses: E0901: 8, 53
fn rec<10> even(n: Int) -> Bool = if n <= 0 { true } else { odd(n - 1) }

fn odd(n: Int) -> Bool = if n <= 0 { false } else { even(n - 1) }

fn main() -> Int = if even(6) { 42 } else { 0 }
