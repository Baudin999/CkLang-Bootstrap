mod Main

// `count` is misspelled `cuont`, a name nothing binds.
// refuses: E0852: 7, 5
fn main() -> Int {
    let count: Int = 3;
    cuont
}
