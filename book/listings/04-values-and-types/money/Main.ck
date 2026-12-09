mod Main

// The stdlib's `Currencies.ck` claims `$` and `EUR` as prefixes: the marker stands in front of the body.
// Each annotation spells what the literal is: the currency its marker names and the places its body writes.
test fn a_marker_in_front() -> Unit {
    let price: Money<currency: USD, places: 2> = $12.99;
    let euros: Money<currency: EUR, places: 2> = EUR23.44;
    Assert::that(price.amount == 12.99);
    Assert::that(euros.amount == 23.44)
}

// A body with no fraction has 0 places, and a body keeps every place it writes: `$12.999` has 3. A point with no
// fraction after it, as `12.`, writes a Decimal of 0 places.
test fn the_body_keeps_its_places() -> Unit {
    let whole: Money<currency: USD, places: 0> = $12;
    let fine: Money<currency: USD, places: 3> = $12.999;
    Assert::that(whole.amount == 12.);
    Assert::that(fine.amount == 12.999)
}

// returns: 0
fn main() -> Int = 0
