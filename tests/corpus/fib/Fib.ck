mod Fib

fn rec<100> fib(n: Int) -> Int or IntegerBound {
    if n <= 1 {
        n
    } else {
        match fib(n - 1) {
        | bound: IntegerBound => bound
        | a: Int => {
            match fib(n - 2) {
            | bound: IntegerBound => bound
            | b: Int => Int::checked(a + b)
            }
        }
        }
    }
}

fn fib_linear(n: Int) -> Int or IntegerBound = fib_acc(n, 0, 1)

// a and b are neighbours in the sequence; each step moves both one place on.
fn rec<100> fib_acc(remaining: Int, a: Int, b: Int) -> Int or IntegerBound {
    if remaining <= 0 {
        a
    } else {
        match Int::checked(a + b) {
        | bound: IntegerBound => bound
        | next: Int => fib_acc(remaining - 1, b, next)
        }
    }
}

// The sequence from fib(0) runs 0, 1, 1, 2, 3, 5, 8, 13, 21, 34, 55: fib(10) is 55.
test fn fib_of_ten_is_fifty_five() -> Unit {
    match fib(10) {
    | n: Int => Assert::that(n == 55)
    | IntegerBound => Assert::that(false)
    }
}
