mod Main

newtype Percent = u8

record NoPercent { n: Int }

impl Literal<Percent> {
    fn from(n: Int) -> Percent or NoPercent {
        if n < 0 || n > 100 {
            NoPercent { n: n }
        } else {
            n::<u8>::<Percent>
        }
    }
}

// ANCHOR: main
// 150 is past 100, so the door answers NoPercent while compiling, and the literal is refused.
// refuses: E0932: 21, 26
fn main() -> Int {
    let share: Percent = 150;
    share::<u8>::<Int>
}
// ANCHOR_END: main
