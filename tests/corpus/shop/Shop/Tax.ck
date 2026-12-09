mod Tax

fn added(cents: Int) -> Int = cents + cents * percent / 100

test fn the_tax_adds_a_tenth() -> Unit {
    Assert::that(added(200) == 220)
}
