mod Strict provides Guard

data Refused composes Error {
  TooBig,
}

fn admit(n: Int) -> Int effect Panic {
  match n > 0 {
    true  -> Panic::raise(Refused::TooBig, "a positive number is refused")
    false -> n
  }
}
