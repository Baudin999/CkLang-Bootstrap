mod Main

// T is any type, and not every type has `+`.
// refuses: E0957: 5, 26
fn twice<T>(t: T) -> T = t + t

fn main() -> Int = twice(21)
