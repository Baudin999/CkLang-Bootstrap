mod Main

// ANCHOR: money
// An amount of money in cents.
record Amount { cents: Int }

// `a + b` is a call of the trait Add at the types of a and b, so an impl of Add gives Amount its `+`.
impl Add<Amount, Amount, Amount> {
    fn add(a: Amount, b: Amount) -> Amount = Amount { cents: a.cents + b.cents }
}

// `==` is Equals, and `!=` its second method.
impl Equals<Amount> {
    fn equals(a: Amount, b: Amount) -> Bool = a.cents == b.cents
    fn not_equals(a: Amount, b: Amount) -> Bool = a.cents != b.cents
}
// ANCHOR_END: money

// ANCHOR: main
// 1.50 and 2.25 make 3.75: 375 cents.
// returns: 375
fn main() -> Int {
    let total: Amount = Amount { cents: 150 } + Amount { cents: 225 };
    if total == Amount { cents: 375 } { total.cents } else { 0 }
}
// ANCHOR_END: main
