mod Main

record NoPath { from: Int, to: Int }
record Closed { gate: Int }

fn distance(to: Int) -> Int or NoPath = if to > 5 { NoPath { from: 1, to: to } } else { to }

// refuses: E0988: 22, 54
// refuses: E0989: 25, 44
// refuses: E0990: 28, 28
// refuses: E0991: 31, 24
// refuses: E0992: 34, 28
// refuses: E0789: 39, 28

// ANCHOR: walls
fn half(n: i32) -> i32 = n / 2
fn wide(r: Int or NoPath or Closed) -> Int = 0
fn id<T>(t: T) -> T = t
fn scale(k: Int, n: Int) -> Int = k * n

// No i32 comes down, so half would never run.
fn never(to: Int) -> i32 or NoPath = distance(to) |> half

// Closed does not come down, so wide's parameter is wider than what reaches it.
fn wider(to: Int) -> Int = distance(to) |> wide

// id is generic: its parameter names no side to pick.
fn generic() -> Int = 5 |> id

// A step takes one value, the one coming down.
fn two() -> Int = 5 |> scale

// A lambda step writes its parameter's type, which picks the side.
fn untyped() -> Int = 5 |> n => n + 1

// A lambda step reads the scope around it and never writes it.
fn fenced() -> Int {
    let mut total: Int = 0;
    3 |> (n: Int) => { mut total with n; n }
}
// ANCHOR_END: walls

fn main() -> Int = 0
