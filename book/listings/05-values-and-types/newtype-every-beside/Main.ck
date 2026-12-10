mod Main

// Meters derives every impl of Int, its Mul among them, and declares a Mul of its own too: one source answers each
// trait, so the `derive(*)` is refused.
// refuses: E1011: 6, 22
newtype Meters = Int derive(*)

newtype SquareMeters = Int

impl Mul<Meters, Meters, SquareMeters> {
    fn mul(a: Meters, b: Meters) -> SquareMeters = (a::<Int> * b::<Int>)::<SquareMeters>
}

fn main() -> Int = 0
