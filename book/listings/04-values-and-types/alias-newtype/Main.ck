mod Main

// ANCHOR: types
// An alias is another name for the same type: an Age is a u8.
type Age = u8

// A newtype is a type of its own, laid out as its representation: a Meters is no Int.
newtype Meters = Int
// ANCHOR_END: types

// ANCHOR: alias
// An Age goes where a u8 goes, and takes u8's `+`.
fn next_year(age: Age) -> u8 = age + 1
// ANCHOR_END: alias

// ANCHOR: newtype
// Two Meters add up through Int's `+`, and the sum is a Meters.
fn there_and_back(way: Meters) -> Meters = way + way
// ANCHOR_END: newtype

// ANCHOR: own
newtype SquareMeters = Int

// A newtype's own impl wins over the one it inherits: two Meters multiply into SquareMeters.
impl Mul<Meters, Meters, SquareMeters> {
    fn mul(a: Meters, b: Meters) -> SquareMeters = (a::<Int> * b::<Int>)::<SquareMeters>
}

fn floor_area(width: Meters, depth: Meters) -> SquareMeters = width * depth
// ANCHOR_END: own

test fn a_room_of_3_by_4() -> Unit = Assert::that(floor_area(3::<Meters>, 4::<Meters>)::<Int> == 12)

// ANCHOR: main
// 20 meters there and back is 40, and an Age of 1 is 2 next year: 42.
// returns: 42
fn main() -> Int {
    let walked: Meters = there_and_back(20::<Meters>);
    let age: Age = 1;
    walked::<Int> + next_year(age)::<Int>
}
// ANCHOR_END: main
