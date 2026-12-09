mod Main

fn apply(f: Fn(Int) -> Int, n: Int) -> Int = f(n)

// A lambda goes straight into a call, so a `let` that keeps one is refused.
// refuses: E0942: 8, 14
fn main() -> Int {
    let inc: Fn(Int) -> Int = k => k + 1;
    apply(k => k + 1, 41)
}
