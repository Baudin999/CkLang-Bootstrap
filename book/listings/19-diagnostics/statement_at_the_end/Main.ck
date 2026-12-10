mod Main

// The body answers an Int, so it ends with the expression that is its value. The `;` after `n * 2` stands where the
// parser expects the `}` that closes the body.
// refuses: E0156: 8, 10
fn main() -> Int {
    let n: Int = 4;
    n * 2;
}
