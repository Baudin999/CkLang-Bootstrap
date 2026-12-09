mod Main

// `total` is declared `let mut`, and nothing writes it: Law 4 refuses a declaration that says more than the code does.
// refuses: E0784: 6, 9
fn main() -> Int {
    let mut total: Int = 5;
    total
}
