mod Main

// An i8 holds -128 to 127, so 300 does not fit it.
// refuses: E0764: 6, 17
fn main() -> Int {
    let b: i8 = 300;
    b::<Int>
}
