mod Main

// The numbers of a list, added up.
fn sum_x(xs: List<Int, 4>) -> Int {
    let mut sum: Int = 0;
    for x in xs {
        mut sum with sum + x;
    }
    sum
}

// 1 + 2 + 3 + 4 is 10.
// returns: 10
fn main() -> Int = sum_x([1, 2, 3, 4])
