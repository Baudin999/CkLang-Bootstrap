mod Primes

// The sieve covers the numbers below its size. Each number takes a pass, and the multiples of a prime, 2 the least,
// take at most half the sieve.
const sieve: Int = 100;
const multiples: Int = sieve / 2;

fn primes_below(limit: Int) -> Int {
    let mut composite: List<Bool, sieve> = [];
    let mut count: Int = 0;
    let mut n: Int = 2;
    while<sieve> n < limit {
        match composite[n] {
        | Some(taken) => { }
        | None => {
            mut count with count + 1;
            let mut multiple: Int = n * n;
            while<multiples> multiple < limit {
                mut composite[multiple] with true;
                mut multiple with multiple + n;
            }
        }
        }
        mut n with n + 1;
    }
    count
}
