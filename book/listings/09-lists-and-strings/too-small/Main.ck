mod Main

// A comprehension may write one element per slot of xs, 4, and small holds 2.
// refuses: E0715: 7, 31
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2];
    let small: List<Int, 2> = [for n in xs => n];
    small.pos()
}
