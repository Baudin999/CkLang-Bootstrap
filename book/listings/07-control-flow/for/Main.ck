mod Main

// ANCHOR: list
// `for x in xs` visits each filled slot of a list, in order. The list's size bounds the loop, so it needs no bound of
// its own.
fn sum(xs: List<Int, size: 8>) -> Int {
    let mut total: Int = 0;
    for x in xs {
        mut total with total + x;
    }
    total
}
// ANCHOR_END: list

// ANCHOR: index
// `for (x, i) in xs` binds each element and the index of its slot.
fn weighted(xs: List<Int, size: 8>) -> Int {
    let mut total: Int = 0;
    for (x, i) in xs {
        mut total with total + x * i;
    }
    total
}
// ANCHOR_END: index

// ANCHOR: count
// The rows of a triangle of stacked coins.
const rows: Int = 6;

// `for i in rows` counts i from 0 to rows - 1: the coins of every row added up.
fn triangle() -> Int {
    let mut total: Int = 0;
    for i in rows {
        mut total with total + i + 1;
    }
    total
}
// ANCHOR_END: count

test fn sums() -> Unit = Assert::that(sum([1, 2, 3, 4]) == 10)

test fn weights_by_index() -> Unit = Assert::that(weighted([5, 5, 5]) == 15)

test fn counts() -> Unit = Assert::that(triangle() == 21)

// 1 + 2 + ... + 6 is 21, and twice 21 is 42.
// returns: 42
fn main() -> Int = triangle() + sum([1, 2, 3, 4, 5, 6])
