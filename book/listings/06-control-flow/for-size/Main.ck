mod Main

// ANCHOR: fill
// `n` is the size of the list, a value parameter each call pins, so `for i in n` counts to the size of the list passed:
// 3 rounds for a List<Int, 3>, 5 for a List<Int, 5>.
fn fill<n: Size>(mut xs: List<Int, n>) -> Unit {
    for i in n {
        mut xs[i] with i::<Int> * 10;
    }
}
// ANCHOR_END: fill

// Each list is full after its own count of rounds, so its first empty slot is its size: 3 + 5.
// returns: 8
fn main() -> Int {
    let mut small: List<Int, 3> = [];
    let mut large: List<Int, 5> = [];
    fill(small);
    fill(large);
    small.pos() + large.pos()
}
