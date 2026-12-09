mod Main

fn scale(k: Int, n: Int) -> Int = k * n

// A named step is the function's name, never a call: the pipe has no partial application.
// refuses: E0993: 7, 32
fn called() -> Int = 5 |> scale(2)

fn main() -> Int = 0
