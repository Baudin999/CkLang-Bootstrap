mod Main

// ANCHOR: money
// An amount of money in cents.
record Money { cents: Int }

// `a + b` is a call of the trait Add at the types of a and b, so an impl of Add gives Money its `+`.
impl Add<Money, Money, Money> {
    fn add(a: Money, b: Money) -> Money = Money { cents: a.cents + b.cents }
}

// `==` is Equals, and `!=` its second method.
impl Equals<Money> {
    fn equals(a: Money, b: Money) -> Bool = a.cents == b.cents
    fn not_equals(a: Money, b: Money) -> Bool = a.cents != b.cents
}
// ANCHOR_END: money

// ANCHOR: main
// 1.50 and 2.25 make 3.75: 375 cents.
// returns: 375
fn main() -> Int {
    let total: Money = Money { cents: 150 } + Money { cents: 225 };
    if total == Money { cents: 375 } { total.cents } else { 0 }
}
// ANCHOR_END: main
