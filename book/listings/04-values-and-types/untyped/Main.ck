mod Main

// `total` and `copy` write no type: each has the type of its value, an Int.
// returns: 12
fn main() -> Int {
    let total = 5 + 4;
    let copy = total;
    copy + 3
}
