// FS5.2 fixture — mutual recursion (`a → b → a`) with a `rec<4>` bound on one
// member. One bound in the cycle satisfies the rule, so the check is clean.
mod App

fn rec<4> a(n: Int) -> Int { b(n) }

fn b(n: Int) -> Int { a(n) }
