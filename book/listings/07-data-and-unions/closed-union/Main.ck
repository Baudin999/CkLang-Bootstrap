mod Main

record NoPath { from: Int, to: Int }

// The first match forgets NoPath. The second covers it with `_`, which names no side.
// refuses: E0719: 9, 5
// refuses: E0793: 16, 7
fn forgot(r: Int or NoPath) -> Int =
    match r {
    | n: Int => n
    }

fn hid(r: Int or NoPath) -> Int =
    match r {
    | n: Int => n
    | _ => 0
    }

fn main() -> Int = 0
