mod Main

// ANCHOR: sum
// `for` visits the filled slots in order and skips the empty ones.
fn sum(xs: List<Int, size: 6>) -> Int {
    let mut total: Int = 0;
    for x in xs {
        mut total with total + x;
    }
    total
}
// ANCHOR_END: sum

// ANCHOR: weighted
// `for (x, i)` gives each value with its slot.
fn weighted(xs: List<Int, size: 6>) -> Int {
    let mut total: Int = 0;
    for (x, i) in xs {
        mut total with total + x * i;
    }
    total
}
// ANCHOR_END: weighted

// ANCHOR: main
// Slot 1 is emptied, so the loops see 1 in slot 0 and 3 in slot 2: the sum is 4 and the weighted sum 0 + 6.
// 4 * 10 + 6 is 46.
// returns: 46
fn main() -> Int {
    let mut xs: List<Int, 6> = [1, 2, 3];
    xs.clear(1);
    sum(xs) * 10 + weighted(xs)
}
// ANCHOR_END: main
