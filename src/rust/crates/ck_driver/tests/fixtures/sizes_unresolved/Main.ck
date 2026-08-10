// The `ckc sizes` precondition fixture: name resolution FAILS here
// (`nope` is declared nowhere), so the front end raises E0301 and the query
// must refuse to answer at all rather than report sizes over a program whose
// names do not resolve. Consumed by `tests/sizes_query.rs`.

mod Main

record Point {
  x: u64,
}

fn main() -> Int {
  nope();
  0
}
