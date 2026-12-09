mod Main

// A reading of a sensor: whether it is valid, its level and when it was taken.
record Loose { valid: Bool, at: Int, spike: Bool }

// The same three fields, the widest first.
record Tight { at: Int, valid: Bool, spike: Bool }

const loose: Loose = Loose { valid: true, at: 40, spike: false };
const tight: Tight = Tight { at: 2, valid: true, spike: false };

// 40 + 2 is 42.
// returns: 42
fn main() -> Int = loose.at + tight.at
