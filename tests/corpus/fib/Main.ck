mod Main

// The place in the sequence the two definitions are asked for.
const place: Int = 10;

// fib(10) is 55, which fits the Int. The program returns it when the two definitions agree on it.
// returns: 55
fn main() -> Int {
    let naive: Int or IntegerBound = Fib::fib(place);
    let linear: Int or IntegerBound = Fib::fib_linear(place);
    match naive {
    | IntegerBound => 0
    | a: Int => {
        match linear {
        | IntegerBound => 0
        | b: Int => if a == b { a } else { 0 }
        }
    }
    }
}
