mod Main

record Money { cents: Int }

impl Add<Money, Money, Money> {
    fn add(a: Money, b: Money) -> Money = Money { cents: a.cents + b.cents }
}

// Money has an impl of Add and none of Sub, so it has `+` and no `-`.
// refuses: E0728: 12, 10
fn change(paid: Money, price: Money) -> Money =
    paid - price

fn main() -> Int = 0
