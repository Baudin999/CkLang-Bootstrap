mod Main

// Every type a declaration writes must name something, used or not. Nothing
// builds an `R`, calls `f` or constructs a `D`, and each is still E0301,
// because `Nonexistent` names nothing. `P<T>` names its own binder and is
// accepted.
record R { x: Nonexistent }

fn f(a: Nonexistent) -> Int = 1

data D {
   A,
   B(Nonexistent),
}

record P<T> { x: T }

fn main() -> Int {
   42
}
