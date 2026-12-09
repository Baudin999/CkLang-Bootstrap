mod Main

// The numbers of a list, added up.
fn total(xs: List<Int, size: 4>) -> Int {
    let mut sum: Int = 0;
    for x in xs {
        mut sum with sum + x;
    }
    sum
}

// 1 + 2 + 3 + 4 is 10.
// returns: 10
fn main() -> Int = total([1, 2, 3, 4])
