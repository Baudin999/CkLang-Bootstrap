mod Main

// Int has no Not, so a Meters has none to derive: a newtype derives only what its representation has.
// refuses: E1010: 5, 29
newtype Meters = Int derive(Not)

fn main() -> Int = 0
