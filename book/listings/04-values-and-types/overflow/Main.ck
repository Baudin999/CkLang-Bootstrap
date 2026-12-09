mod Main

// Both lets are known, and their product, 2^63, is one past the largest Int, so the compiler refuses it.
// refuses: E0764: 8, 5
fn main() -> Int {
    let big: Int = 4611686018427387904;
    let two: Int = 2;
    big * two
}
