mod Main

// Four bytes added up: each is at most 255, so the sum is at most 1020.
fn bytes(levels: List<u8, size: 4>) -> Int {
    let mut sum: Int = 0;
    for level in levels {
        mut sum with sum + level::<Int>;
    }
    sum
}

// Four Ints added up: two of them may already pass the largest Int.
fn words(levels: List<Int, size: 4>) -> Int {
    let mut sum: Int = 0;
    for level in levels {
        mut sum with sum + level;
    }
    sum
}

// 10 + 11 is 21 either way.
// returns: 42
fn main() -> Int = if bytes([10, 11]) == words([10, 11]) { 42 } else { 0 }
