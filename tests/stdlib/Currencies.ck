// Currencies.ck — money: an amount in one currency, exact to its places. The currency and the places are part of
// Money's type, so `$12 + EUR5` is no sum: two currencies are two types, and the one way across is `convert`, which
// takes a Rate; no rate is built in. Money claims its literals, a currency's marker glued in front of the body:
// `$12.99` is a Money<currency: USD, places: 2>, `EUR23.44` one in EUR, and `$12` one of 0 places. The body reaches
// `from` as the exact Decimal it writes, so the literal costs nothing at run time and loses no digit.

mod Currencies

data Currency { | USD | EUR }

record Money<currency: Currency, places: Size> { amount: Decimal<places: places> }

impl Literal<Money<currency: USD, places: p>, prefix: "$"> {
   fn from(body: Decimal<places: p>) -> Money<currency: USD, places: p> = Money { amount: body }
}

impl Literal<Money<currency: EUR, places: p>, prefix: "EUR"> {
   fn from(body: Decimal<places: p>) -> Money<currency: EUR, places: p> = Money { amount: body }
}

// Two amounts of one currency at one number of places add and subtract as their Decimals do, and raise `Overflow`
// past the i64 their units lie in.
impl Add<Money<currency: c, places: p>, Money<currency: c, places: p>, Money<currency: c, places: p>> {
   fn add(a: Money<currency: c, places: p>, b: Money<currency: c, places: p>) -> Money<currency: c, places: p> = Money { amount: a.amount + b.amount }
}

impl Sub<Money<currency: c, places: p>, Money<currency: c, places: p>, Money<currency: c, places: p>> {
   fn sub(a: Money<currency: c, places: p>, b: Money<currency: c, places: p>) -> Money<currency: c, places: p> = Money { amount: a.amount - b.amount }
}

// How many units of the currency `to` one unit of `from` is worth, exact to its places. A program writes each rate it
// knows; the stdlib knows none.
record Rate<from: Currency, to: Currency, places: Size> { per: Decimal<places: places> }

// `m.convert(rate)`: an amount in another currency, through a rate from its own.
trait Convert<M, R, T> {
   fn convert(m: M, rate: R) -> T
}

// The amount in the rate's currency: the exact product, whose places add, so a rate of 0.9231 on $19.99 answers
// EUR 18.452769, nothing lost. A rate from another currency is no rate of this amount.
impl Convert<Money<currency: c, places: p>, Rate<from: c, to: t, places: r>, Money<currency: t, places: p + r>> {
   fn convert(m: Money<currency: c, places: p>, rate: Rate<from: c, to: t, places: r>) -> Money<currency: t, places: p + r> = Money { amount: m.amount * rate.per }
}
