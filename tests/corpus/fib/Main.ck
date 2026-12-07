mod Main

// The place in the sequence the two definitions are asked for.
const place: Int = 10;

// fib(10) is 55. The program returns it when the two definitions agree on it.
// returns: 55
fn main() -> Int {
    let naive: Int = Fib::fib(place);
    let linear: Int = Fib::fib_linear(place);
    if naive == linear { naive } else { 0 }
}
