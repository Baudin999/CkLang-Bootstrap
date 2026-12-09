mod Main

// `total` is declared by `let`, which binds it once; only a `let mut` may be written.
// refuses: E0788: 7, 9
fn main() -> Int {
    let total: Int = 0;
    mut total with 5;
    total
}
