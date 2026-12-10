mod Main

// A basket of two items: 100 and 250 cents, each with a fifth added, is 120 + 300. The card adds 5, and the tax is 20.
// The bread alone costs 120. 420 + 5 + 20 + 120 is 565.
// returns: 565
fn main() -> Int {
    let bread: Prices::Item = Prices::Item { name: "bread", cents: 100 };
    let items: List<Prices::Item, Limits::basket> = [bread, Item { name: "cheese", cents: 250 }];
    let pay: Prices::Payment = Prices::Payment::Card { fee: 5 };
    Prices::total(items) + Prices::surcharge(pay) + Prices::tax + bread.price()
}
