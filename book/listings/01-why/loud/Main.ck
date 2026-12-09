mod Main

// main's signature names Console, but its body writes nothing, so the check refuses the row.
// refuses: E0509: 6, 18
// ANCHOR: main
fn main() effect Console -> Int = 0
// ANCHOR_END: main
