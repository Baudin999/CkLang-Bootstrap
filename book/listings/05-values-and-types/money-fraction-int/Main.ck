mod Main

newtype Percent = u8

record NoPercent { n: Int }

// This claim's `from` takes an Int, so its literals are whole.
impl Literal<Percent, suffix: "%"> {
    fn from(n: Int) -> Percent or NoPercent {
        if n < 0 || n > 100 {
            NoPercent { n: n }
        } else {
            n::<u8>::<Percent>
        }
    }
}

// `12.5%` writes a fraction no Int holds.
// refuses: E1014: 21, 16
fn main() -> Int {
    let half = 12.5%;
    0
}
