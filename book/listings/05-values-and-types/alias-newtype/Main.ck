mod Main

// ANCHOR: types
// An alias is another name for the same type: an Age is a u8.
type Age = u8

// A newtype is a type of its own, laid out as its representation: a Meters is no Int. It inherits the traits of Int it
// derives, and no other: Int's `+`, its `-` and its order.
newtype Meters = Int derive(Add, Sub, Ord)
// ANCHOR_END: types

// ANCHOR: alias
// An Age goes where a u8 goes, and takes u8's `+`.
fn next_year(age: Age) -> u8 = age + 1
// ANCHOR_END: alias

// ANCHOR: newtype
// Two Meters add up through Int's `+`, and the sum is a Meters.
fn there_and_back(way: Meters) -> Meters = way + way

// One Meters less another is a Meters, through Int's `-`.
fn shortfall(need: Meters, have: Meters) -> Meters = need - have

// Two Meters compare through Int's order.
fn longer(a: Meters, b: Meters) -> Meters = if a > b { a } else { b }
// ANCHOR_END: newtype

// ANCHOR: own
newtype SquareMeters = Int

// Meters derives no Mul, so its own impl says what two Meters multiply into: a SquareMeters.
impl Mul<Meters, Meters, SquareMeters> {
    fn mul(a: Meters, b: Meters) -> SquareMeters = (a::<Int> * b::<Int>)::<SquareMeters>
}

fn floor_area(width: Meters, depth: Meters) -> SquareMeters = width * depth
// ANCHOR_END: own

// ANCHOR: wrapper
// A Line is a String<16> under a name of its own, and keeps every impl of it: its `pos`, where its text ends, is the
// String's.
newtype Line = String<size: 16> derive(*)

fn length(line: Line) -> Int = line.pos()
// ANCHOR_END: wrapper

test fn a_room_of_3_by_4() -> Unit = Assert::that(floor_area(3::<Meters>, 4::<Meters>)::<Int> == 12)

test fn a_shortfall_of_3_from_7() -> Unit = Assert::that(shortfall(7::<Meters>, 3::<Meters>)::<Int> == 4)

test fn the_longer_of_3_and_4() -> Unit = Assert::that(longer(3::<Meters>, 4::<Meters>)::<Int> == 4)

test fn a_line_of_3() -> Unit = Assert::that(length("ckc"::<Line>) == 3)

// ANCHOR: main
// 20 meters there and back is 40, and an Age of 1 is 2 next year: 42.
// returns: 42
fn main() -> Int {
    let walked: Meters = there_and_back(20::<Meters>);
    let age: Age = 1;
    walked::<Int> + next_year(age)::<Int>
}
// ANCHOR_END: main
