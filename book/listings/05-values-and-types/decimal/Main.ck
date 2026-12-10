mod Main

// ANCHOR: decimal
// A price in cents: a Decimal<2> counts hundredths, exactly.
fn total(price: Decimal<places: 2>, count: Int) -> Decimal<2> = price * count

// 0.10 + 0.20 is 0.30 exactly, with no binary rounding, and 1.00 - 0.01 is 0.99.
test fn tenths_add_up() -> Unit = Assert::that(0.10 + 0.20 == 0.30 && 1.00 - 0.01 == 0.99)

// Three items at 19.99 cost 59.97.
test fn three_items() -> Unit = Assert::that(total(19.99, 3) == 59.97)

// A product of two decimals adds their places: 0.15 * 19.99 is the Decimal<4> 2.9985.
test fn a_product_adds_the_places() -> Unit = Assert::that(0.15 * 19.99 == 2.9985)
// ANCHOR_END: decimal

// ANCHOR: widen
// Widening into more places keeps the value: 1.5 is 1.500.
test fn more_places_keep_the_value() -> Unit = Assert::that(1.5::<Decimal<3>> == 1.500)
// ANCHOR_END: widen

// The tests hold the claims; main answers 0.
// returns: 0
fn main() -> Int = 0
