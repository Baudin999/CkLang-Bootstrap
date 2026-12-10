mod Main

// 0 and 1 are every value `n rem 2` can be of a u8, but the compiler does not prove it yet, so the match needs a last
// arm that binds the whole value.
// refuses: E0719: 7, 5
fn parity(n: u8) -> Int =
    match n rem 2 {
    | 0 => 0
    | 1 => 1
    }

fn main() -> Int = parity(3)
