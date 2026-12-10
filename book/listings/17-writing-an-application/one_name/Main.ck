mod Main

// Ledger's header declares the type `Account`, and Main declares a second type of that name.
// refuses: E0312: 5, 8
record Account { owner: Int }

fn main() -> Int = 0
