mod Main

record NoPath { from: Int, to: Int }
record Closed { gate: Int }

fn distance(to: Int) -> Int or NoPath = if to > 5 { NoPath { from: 1, to: to } } else { to }
fn half(n: i32) -> i32 = n / 2
fn wide(r: Int or NoPath or Closed) -> Int = 0
fn id<T>(t: T) -> T = t
fn scale(k: Int, n: Int) -> Int = k * n

// refuses: E0988: 21, 54
// refuses: E0989: 24, 44
// refuses: E0990: 27, 28
// refuses: E0991: 30, 24
// refuses: E0992: 33, 28
// refuses: E0789: 38, 28

// ANCHOR: walls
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
