mod Main

// T is any type, and not every type has `+`.
// refuses: E0957: 5, 23
fn twice(t: T) -> T = t + t

fn main() -> Int = twice(21)
