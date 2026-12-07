mod Fib

fn rec<100> fib(n: Int) -> Int = if n <= 1 { n } else { fib(n - 1) + fib(n - 2) }

fn fib_linear(n: Int) -> Int = fib_acc(n, 0, 1)

// a and b are neighbours in the sequence; each step moves both one place on.
fn rec<100> fib_acc(remaining: Int, a: Int, b: Int) -> Int {
    if remaining <= 0 {
        a
    } else {
        fib_acc(remaining - 1, b, a + b)
    }
}

// The sequence from fib(0) runs 0, 1, 1, 2, 3, 5, 8, 13, 21, 34, 55: fib(10) is 55.
test fn fib_of_ten_is_fifty_five() -> Unit = Assert::that(fib(10) == 55)
