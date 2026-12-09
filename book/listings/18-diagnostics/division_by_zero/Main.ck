mod Main

// The divisor is known to be 0, so the division raises whenever it runs.
// refuses: E0771: 7, 5
fn main() -> Int {
    let zero: Int = 0;
    10 / zero
}
