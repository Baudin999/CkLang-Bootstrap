mod Main

// ANCHOR: defs
record NoPath { to: Int }

// A distance past 5 has no path. Any other is the distance itself.
fn distance(to: Int) -> Int or NoPath = if to > 5 { NoPath { to: to } } else { to }

fn double(km: Int) -> Int = km * 2

fn read(d: Int or NoPath) -> Int = match d {
| n: Int => n
| p: NoPath => p.to
}
// ANCHOR_END: defs

// ANCHOR: steps
// A Fn parameter is a step as a named function is: on a value that is no union it is the call f(x).
fn on(x: Int, f: Fn(Int) -> Int) -> Int = x |> f

// On a union, f's parameter names the Int side, so f takes it and a NoPath skips f.
fn through(to: Int, f: Fn(Int) -> Int) -> Int or NoPath = distance(to) |> f
// ANCHOR_END: steps

// ANCHOR: main
// A named function and a lambda go to the same parameter. on(3, double) is 6. through(4, double) is 8, and
// through(4, n => n + 1) is 5. distance(8) is a NoPath, which skips f and reads as its 8. 6 + 8 + 5 + 8 is 27.
// returns: 27
fn main() -> Int {
    let a: Int = on(3, double);
    let b: Int = read(through(4, double));
    let c: Int = read(through(4, n => n + 1));
    let d: Int = read(through(8, double));
    a + b + c + d
}
// ANCHOR_END: main
