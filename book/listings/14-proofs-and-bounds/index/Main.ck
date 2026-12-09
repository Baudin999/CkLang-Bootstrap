mod Main

// The level in slot i, or 0. The test keeps i inside the list.
fn guarded(levels: List<Int, size: 4>, i: Int) -> Int {
    if i >= 0 && i < levels.len() {
        match levels[i] { | Some(v) => v | None => 0 }
    } else {
        0
    }
}

// The level in slot i, or 0. Nothing here keeps i inside the list.
fn bare(levels: List<Int, size: 4>, i: Int) -> Int = match levels[i] { | Some(v) => v | None => 0 }

// The probe answers slot 1, which holds 20, so both functions answer 20.
// returns: 42
fn main() effect Sensor -> Int {
    let levels: List<Int, 4> = [10, 20, 12];
    let at: Int = Sensor::slot();
    if guarded(levels, at) == bare(levels, at) { 42 } else { 0 }
}
