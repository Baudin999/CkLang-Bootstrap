mod Main

data Refusal composes Error {
   Inexact,
}

// No `effect Panic` row on a body that raises.
fn quotient(a: Int, b: Int) -> Int {
   match ((a / b) * b) == a {
      true  -> a / b
      false -> Panic::raise(Refusal::Inexact, "not exact")
   }
}

fn main() -> Int {
   let r = quotient(6, 12);
   r
}
