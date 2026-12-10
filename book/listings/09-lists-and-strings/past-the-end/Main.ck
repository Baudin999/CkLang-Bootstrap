mod Main

// xs has the slots 0 and 1, and `at` is 2 whenever the read runs.
// refuses: E0756: 8, 14
fn main() -> Int {
    let xs: List<Int, 2> = [1, 2];
    let at: Int = 2;
    match xs[at] {
    | Some(v) => v
    | None => 0
    }
}
