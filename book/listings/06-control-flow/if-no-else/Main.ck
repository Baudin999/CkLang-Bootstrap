mod Main

// Without an `else` the `if` has no value when its test fails, so a `let` cannot take it.
// refuses: E0719: 6, 18
fn sign(n: Int) -> Int {
    let s: Int = if n > 0 { 1 };
    s
}

fn main() -> Int = sign(5)
