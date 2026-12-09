mod Cart

// Line is the neighbour Shop::Cart::Line in this folder, and the tax stands one folder up, so its path names it in full.
fn checkout(lines: List<Item, size: capacity>) -> Int {
    let mut sum: Int = 0;
    for line in lines {
        mut sum with sum + Line::cost(line);
    }
    Shop::Tax::added(sum)
}

test fn an_empty_cart_costs_nothing() -> Unit {
    Assert::that(checkout([]) == 0)
}
