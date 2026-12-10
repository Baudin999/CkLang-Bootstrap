mod Main

fn apply(f: Fn(Int) -> Int, n: Int) -> Int = f(n)

// A lambda reads the scope around it and never writes it, so the write of `calls` is refused.
// refuses: E0789: 10, 13
fn main() -> Int {
    let mut calls: Int = 0;
    apply(k => {
        mut calls with calls + 1;
        k
    }, 41)
}
