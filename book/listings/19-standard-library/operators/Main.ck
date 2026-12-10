mod Main

// ANCHOR: chains
// `*` stands higher on the ladder than `+`, so 2 + 3 * 4 is 2 + 12, 14.
fn ladder() -> Int = 2 + 3 * 4

// One precedence groups left to right, as written: 10 - 4 + 2 is (10 - 4) + 2, 8, and never 10 - (4 + 2).
fn chain() -> Int = 10 - 4 + 2
// ANCHOR_END: chains

// 14 + 8 is 22.
// returns: 22
fn main() -> Int = ladder() + chain()
