mod Main

// DESIGNED gap: a type written inside a `fn` body is not read by the
// unknown-type check yet, so this `let` annotation names nothing and the
// project checks clean. This fixture fails the day the body check lands, and
// chapter 3 is edited with it.
fn f() -> Int {
   let a: Nonexistent = 1;
   7
}

fn main() -> Int {
   42
}
