mod Main

// The stdlib knows no rate, so the program writes one: 0.9231 euros for a dollar. `convert` answers the exact
// product, and its places add: 2 and 4 make Money<currency: EUR, places: 6>.
// returns: 1
fn main() -> Int {
    let price = $19.99;
    let rate: Rate<from: USD, to: EUR, places: 4> = Rate { per: 0.9231 };
    let euros: Money<currency: EUR, places: 6> = price.convert(rate);
    if euros.amount == 18.452769 { 1 } else { 0 }
}
