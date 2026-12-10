mod Main

// A list of 4 slots holds 3 levels, in the slots 0 to 2. Slot 3 lies inside the capacity, but it is empty.
// returns: 42
fn main() -> Int {
    let levels: List<Int, 4> = [10, 20, 12];
    match levels[3] { | Some(v) => v | None => 42 }
}
