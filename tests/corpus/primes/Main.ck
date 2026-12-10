mod Main

// The numbers below this one are sifted.
const limit: Int = Primes::sieve;

// There are 25 primes below 100.
fn main() -> Int = Primes::primes_below(limit)
