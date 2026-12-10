mod Main

// The mean of the filled slots of a list.
fn average(xs: List<Int, size: 4>) -> Int {
    let mut sum: Int = 0;
    let mut count: Int = 0;
    for x in xs {
        mut sum with sum + x;
        mut count with count + 1;
    }
    sum / count
}

// 2 + 4 + 6 + 8 is 20, over 4 numbers: 5.
// returns: 5
fn main() -> Int = average([2, 4, 6, 8])
