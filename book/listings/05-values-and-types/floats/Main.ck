mod Main

// ANCHOR: floats
// A float is an IEEE 754 binary64, f64, or binary32, f32. A fractional literal where an f64 is expected is the nearest
// f64.
fn hypotenuse(a: f64, b: f64) -> f64 = (a * a + b * b).sqrt()

test fn three_four_five() -> Unit = Assert::that(hypotenuse(3.0, 4.0) == 5.0)

// A float turns into an Int by a named rounding: round takes a half away from 0, floor goes down.
test fn rounding_is_named() -> Unit {
    let half: f64 = 2.5;
    Assert::that(half.round() == 3 && half.truncate() == 2 && half.ceil() == 3 && half.floor() == 2)
}
// ANCHOR_END: floats

// 41.5 rounds a half away from 0, to 42.
// returns: 42
fn main() -> Int {
    let x: f64 = 41.5;
    x.round()
}
