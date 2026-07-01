// FS5.2 fixture — transitive recursion (`a → b → c → a`) with NO bound anywhere.
// A single 3-member cycle, rejected once with E0901.
mod App

fn a(n: Int) -> Int { b(n) }

fn b(n: Int) -> Int { c(n) }

fn c(n: Int) -> Int { a(n) }
