mod Main

// ANCHOR: in-place
// The greatest common divisor, by Euclid. The self-call is the last thing gcd does, so it is replaced in place: the
// arguments overwrite the parameters, and the code jumps back to its start. One frame serves every level.
fn rec<100> gcd(a: Int, b: Int) -> Int = if b == 0 { a } else { gcd(b, a rem b) }
// ANCHOR_END: in-place

test fn euclid() -> Unit = Assert::that(gcd(84, 36) == 12)

// The greatest common divisor of 1071 and 462 is 21.
// returns: 21
fn main() -> Int = gcd(1071, 462)
