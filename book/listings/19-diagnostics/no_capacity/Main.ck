mod Main

// A list's type says how many slots it has. `List<Int>` says none, so the compiler cannot lay it out.
// refuses: E0794: 6, 13
fn main() -> Int {
    let xs: List<Int> = [1, 2, 3];
    0
}
