mod Main

// ANCHOR: at
// A read of a slot answers an Option: Some of its value when the slot is filled, None when it is empty.
fn at(xs: List<Int, size: 4>, i: Int) -> Int =
    match xs[i] {
    | Some(v) => v
    | None => 100
    }
// ANCHOR_END: at

// ANCHOR: main
// Slot 1 holds 2, and slot 3 lies inside the capacity but was never written: 2 + 100 is 102.
// returns: 102
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2];
    at(xs, 1) + at(xs, 3)
}
// ANCHOR_END: main
