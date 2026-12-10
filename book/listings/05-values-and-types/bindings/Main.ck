mod Main

// ANCHOR: const
// The number of wheels on a car, fixed when the program is compiled.
const wheels: Int = 4;
// ANCHOR_END: const

// ANCHOR: let
// The wheels of a number of cars: `total` is named once and never changes.
fn all_wheels(cars: Int) -> Int {
    let total: Int = cars * wheels;
    total
}
// ANCHOR_END: let

// ANCHOR: mut
// Counts up in two steps: 3 cars, then 2 more.
fn counted() -> Int {
    let mut cars: Int = 3;
    mut cars with cars + 2;
    cars
}
// ANCHOR_END: mut

// ANCHOR: region
// A `mut { }` block writes with `=`, top to bottom: `y = x + y` reads the x the line before wrote.
fn region() -> Int {
    let mut x: Int = 0;
    let mut y: Int = 2;
    mut {
        x = 10;
        y = x + y;
    }
    y
}
// ANCHOR_END: region

test fn five_cars() -> Unit = Assert::that(counted() == 5 && all_wheels(5) == 20)

// The region answers 10 + 2.
// returns: 12
fn main() -> Int = region()
