mod Main

// A share of a whole, from 0 to 100.
newtype Percent = u8

// What a claim answers for a number outside 0 to 100.
record NoPercent { n: Int }

// `12%` is a Percent only because this claim owns `%`. Its `from` runs while compiling, on the digits.
impl Literal<Percent, suffix: "%"> {
    fn from(n: Int) -> Percent or NoPercent {
        if n < 0 || n > 100 {
            NoPercent { n: n }
        } else {
            n::<u8>::<Percent>
        }
    }
}

// `12%` makes `share` a Percent, and 100% fits.
// returns: 112
fn main() -> Int {
    let share = 12%;
    let full = 100%;
    share::<u8>::<Int> + full::<u8>::<Int>
}
