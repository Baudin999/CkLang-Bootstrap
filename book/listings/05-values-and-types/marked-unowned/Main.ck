mod Main

newtype Percent = u8

// No claim owns `%`, so `12%` is no value.
// refuses: E0998: 8, 17
fn main() -> Int {
    let share = 12%;
    0
}
