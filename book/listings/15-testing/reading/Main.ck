mod Main

// A reading of a sensor: whether it is valid, its level and when it was taken.
record Reading { valid: Bool, level: i32, at: Int }

// The level of a valid reading, or 0.
fn level(r: Reading) -> Int = if r.valid { r.level::<Int> } else { 0 }

// A valid reading of level 42.
// returns: 42
fn main() -> Int {
    let r: Reading = Reading { valid: true, level: 42, at: 7 };
    level(r)
}
