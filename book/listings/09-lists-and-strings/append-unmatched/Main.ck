mod Main

// The append's answer may be CollectionFull, and a statement would drop it.
// refuses: E0863: 7, 5
fn main() -> Int {
    let mut xs: List<Int, 4> = [1];
    xs.append([2]);
    xs.pos()
}
