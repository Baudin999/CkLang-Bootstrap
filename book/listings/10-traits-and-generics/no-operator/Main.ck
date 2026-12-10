mod Main

record Amount { cents: Int }

impl Add<Amount, Amount, Amount> {
    fn add(a: Amount, b: Amount) -> Amount = Amount { cents: a.cents + b.cents }
}

// Amount has an impl of Add and none of Sub, so it has `+` and no `-`.
// refuses: E0728: 12, 10
fn change(paid: Amount, price: Amount) -> Amount =
    paid - price

fn main() -> Int = 0
