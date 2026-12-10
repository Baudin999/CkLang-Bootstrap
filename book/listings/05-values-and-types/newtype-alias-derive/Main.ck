mod Main

// An alias is the type it names, so it has no representation of its own to derive from.
// refuses: E1008: 5, 15
type Age = u8 derive(Add)

fn main() -> Int = 0
