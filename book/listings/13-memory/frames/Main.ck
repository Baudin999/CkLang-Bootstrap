mod Main

// The bytes of a list, added up. Four bytes of at most 255 add up to at most 1020, so the sum never overflows.
fn total(levels: List<u8, size: 4>) -> Int {
    let mut sum: Int = 0;
    for level in levels {
        mut sum with sum + level::<Int>;
    }
    sum
}

// 10 + 20 + 12 is 42.
// returns: 42
fn main() -> Int {
    let levels: List<u8, 4> = [10, 20, 12];
    total(levels)
}
