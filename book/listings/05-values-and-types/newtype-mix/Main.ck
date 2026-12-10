mod Main

newtype Meters = Int derive(Add)

// A Meters is no Int, so `+` of a Meters and an Int finds no impl: the Add Meters derives takes two Meters.
// refuses: E0728: 9, 10
fn main() -> Int {
    let way: Meters = 40::<Meters>;
    (way + 2)::<Int>
}
