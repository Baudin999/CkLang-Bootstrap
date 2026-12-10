mod Prices

// The price with the tax added. It is in no header, so it is Prices' own.
fn taxed(cents: Int) -> Int = cents + cents * tax / 100

// An impl belongs in a `.ck` file, never in a header.
impl Priced<Item> {
    fn price(x: Item) -> Int = taxed(x.cents)
}

fn total(items: List<Item, size: Limits::basket>) -> Int {
    let mut sum: Int = 0;
    for item in items {
        mut sum with sum + item.price();
    }
    sum
}

fn surcharge(pay: Payment) -> Int =
    match pay {
    | Cash => 0
    | Card { fee } => fee
    }

// A test reaches the module's own functions.
test fn the_tax_adds_a_fifth() -> Unit = Assert::that(taxed(500) == 600)
