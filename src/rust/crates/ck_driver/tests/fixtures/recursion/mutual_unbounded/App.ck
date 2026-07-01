// FS5.2 fixture — mutual recursion (`a → b → a`) with NO bound on either. The
// cycle declares no depth, so the recursion-safety check rejects it with E0901
// naming both functions.
mod App

fn a(n: Int) -> Int { b(n) }

fn b(n: Int) -> Int { a(n) }
