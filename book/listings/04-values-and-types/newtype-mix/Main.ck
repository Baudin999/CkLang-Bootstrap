mod Main

newtype Meters = Int

// A Meters is no Int, so `+` of a Meters and an Int finds no impl.
// refuses: E0728: 9, 10
fn main() -> Int {
    let way: Meters = 40::<Meters>;
    (way + 2)::<Int>
}
