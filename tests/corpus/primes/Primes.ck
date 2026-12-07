mod Primes

fn primes_below(limit: Int) -> Int {
    let mut composite: List<Bool, 100> = [];
    let mut count: Int = 0;
    let mut n: Int = 2;
    while<100> n < limit {
        match composite[n] {
        | Some(taken) => { }
        | None => {
            mut count with count + 1;
            let mut multiple: Int = n * n;
            while<50> multiple < limit {
                mut composite[multiple] with true;
                mut multiple with multiple + n;
            }
        }
        }
        mut n with n + 1;
    }
    count
}
