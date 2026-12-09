mod Main

// Currencies.ck claims the word `EUR`, so `EUR23` is a euro literal. `x12` and `MAX2` are words no claim owns, so
// they stay names.
fn x12() -> Int = 12

// `23.` is a Decimal of 0 places, as in the listing above.
test fn a_claimed_word_is_a_marker() -> Unit {
    let held: Money<currency: EUR, places: 0> = EUR23;
    Assert::that(held.amount == 23.)
}

test fn an_unclaimed_word_stays_a_name() -> Unit {
    let MAX2 = 2;
    Assert::that(x12() + MAX2 == 14)
}

// returns: 0
fn main() -> Int = 0
