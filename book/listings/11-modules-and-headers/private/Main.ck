mod Main

// Main reaches double through the header, and twice not at all.
// refuses: E0313: 5, 44
fn main() -> Int = Util::double(2) + Util::twice(2)
