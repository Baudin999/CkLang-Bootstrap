mod Main

data Refusal composes Error {
   Inexact,
}

fn divides(a: Int, b: Int) -> Bool = ((a / b) * b) == a

fn quotient(a: Int, b: Int) -> Int effect Panic {
   match divides(a, b) {
      true  -> a / b
      false -> Panic::raise(Refusal::Inexact,
                  "this division is not exact, and nothing here truncates")
   }
}

fn main() -> Int {
   let r = quotient(6, 12);
   r
}
