mod Main

// ANCHOR: door
// A share of a whole, from 0 to 100.
newtype Percent = u8

// What the door answers for a number outside 0 to 100.
record NoPercent { n: Int }

// The door: a literal written where a Percent is expected goes through `from` while compiling.
impl Literal<Percent> {
    fn from(n: Int) -> Percent or NoPercent {
        if n < 0 || n > 100 {
            NoPercent { n: n }
        } else {
            n::<u8>::<Percent>
        }
    }
}
// ANCHOR_END: door

// ANCHOR: use
// 40 lies within 0 to 100, so the door answers a Percent.
// returns: 40
fn main() -> Int {
    let share: Percent = 40;
    share::<u8>::<Int>
}
// ANCHOR_END: use
