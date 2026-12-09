mod Main

// A plain `for` reads the list it walks and never writes it, so the write of `xs[i]` is refused.
// refuses: E0772: 8, 13
fn main() -> Int {
    let mut xs: List<Int, 4> = [1, 2, 3];
    for (x, i) in xs {
        mut xs[i] with x * x;
    }
    xs.pos()
}
