mod Main

// xs is a plain `let`, and append writes its list.
// refuses: E0788: 7, 11
fn main() -> Int {
    let xs: List<Int, 4> = [1];
    match xs.append([2]) {
    | Unit => {}
    | CollectionFull => {}
    }
    xs.pos()
}
