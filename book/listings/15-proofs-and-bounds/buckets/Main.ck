mod Main

// The level in the slot a key's low 4 bits pick. `& 15` keeps only those bits, so the slot lies in 0 to 15.
fn low(levels: List<Int, size: 16>, key: Int) -> Int = match levels[key & 15] { | Some(v) => v | None => 0 }

// The level in the slot a key's top 4 bits pick. `>> 60` keeps the sign, so they lie in -8 to 7, and 8 more in 0 to 15.
fn top(levels: List<Int, size: 16>, key: Int) -> Int = match levels[(key >> 60) + 8] { | Some(v) => v | None => 0 }

// -31 ends in the bits 0001, so its low bits pick slot 1, which holds 40. Its top 4 bits are all 1, so they read -1
// and pick slot 7, which holds 2.
// returns: 42
fn main() -> Int {
    let levels: List<Int, 16> = [0, 40, 0, 0, 0, 0, 0, 2];
    if low(levels, -31) == 40 && top(levels, -31) == 2 { 42 } else { 0 }
}
