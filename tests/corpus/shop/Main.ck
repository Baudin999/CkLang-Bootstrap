mod Main

// A cart of three lines: 2 of 150 cents, 1 of 400 and 3 of 50, 850 cents before tax. The tax adds a tenth, 85, so the
// cart comes to 935.
// returns: 935
fn main() -> Int {
    let cart: List<Item, Shop::Cart::capacity> = [
        Item { units: 2, cents: 150 },
        Item { units: 1, cents: 400 },
        Item { units: 3, cents: 50 }
    ];
    Shop::Cart::checkout(cart)
}
