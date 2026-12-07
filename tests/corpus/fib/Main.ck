mod Main

// fib(10) is 55. The program returns it when the two definitions agree on it.
// returns: 55
fn main() -> Int {
    let naive: Int = Fib::fib(10);
    let linear: Int = Fib::fib_linear(10);
    if naive == linear { naive } else { 0 }
}
