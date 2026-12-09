mod Main

newtype Meters = Int derive(Add, Ord)

// A Leg is a newtype over Meters, and derives Meters' Add, which is Int's, read at Leg. It derives no Ord: two Legs
// do not compare.
newtype Leg = Meters derive(Add)

fn walked(out: Leg, back: Leg) -> Leg = out + back

// 20 meters out and 22 back is 42.
// returns: 42
fn main() -> Int {
    let total: Leg = walked(20::<Meters>::<Leg>, 22::<Meters>::<Leg>);
    total::<Meters>::<Int>
}
