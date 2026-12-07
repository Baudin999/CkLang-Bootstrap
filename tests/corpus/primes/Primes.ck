mod Primes

// The least prime: the sieve starts there, since no number below it is prime.
const smallest: Int = 2;

// The sieve covers the numbers below its size. Each number takes a pass, and the multiples of a prime, 2 the least,
// take at most half the sieve.
const sieve: Int = 100;
const multiples: Int = sieve / 2;

// A filled slot is a number marked composite: the sieve covers the numbers 0 to 99.
type Sieve = List<Bool, sieve>

fn primes_below(limit: Int) -> Int {
    let mut composite: Sieve = [];
    let mut count: Int = 0;
    let mut n: Int = smallest;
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
