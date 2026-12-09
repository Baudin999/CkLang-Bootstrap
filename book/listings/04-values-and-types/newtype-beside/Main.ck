mod Main

// Meters derives Int's Mul and declares a Mul of its own too: one source answers each trait.
// refuses: E1011: 5, 34
newtype Meters = Int derive(Add, Mul)

newtype SquareMeters = Int

impl Mul<Meters, Meters, SquareMeters> {
    fn mul(a: Meters, b: Meters) -> SquareMeters = (a::<Int> * b::<Int>)::<SquareMeters>
}

fn main() -> Int = 0
