mod Primes

// The least prime: the sieve starts there, since no number below it is prime.
const smallest: Int = 2;

// Each number of the sieve takes a pass, and the multiples of a prime, 2 the least, take at most half the sieve.
const multiples: Int = sieve / 2;

// A filled slot is a number marked composite: the sieve covers the numbers 0 to 99.
type Sieve = List<Bool, size: sieve>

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

// The sieve starts at 2, the least prime, so no number below 2 is counted.
test fn no_prime_lies_below_two() -> Unit = Assert::that(primes_below(2) == 0)

// Below 10 the primes are 2, 3, 5 and 7: 4, 6, 8 and 9 are multiples of 2 or 3.
test fn four_primes_lie_below_ten() -> Unit = Assert::that(primes_below(10) == 4)

// Below 30 the primes are 2, 3, 5, 7, 11, 13, 17, 19, 23 and 29: each number from 4 to 29 that is not one of them is a
// multiple of 2, 3 or 5, the primes whose square lies below 30.
test fn ten_primes_lie_below_thirty() -> Unit = Assert::that(primes_below(30) == 10)
