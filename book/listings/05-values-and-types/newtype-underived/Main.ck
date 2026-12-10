mod Main

newtype Meters = Int derive(Add, Sub, Ord)

// Meters derives no Mul, so `*` of two Meters finds no impl, though Int has one.
// refuses: E0728: 9, 10
fn main() -> Int {
    let way: Meters = 40::<Meters>;
    (way * way)::<Int>
}
