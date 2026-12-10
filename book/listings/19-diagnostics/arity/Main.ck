mod Main

fn area(width: Int, height: Int) -> Int = width * height

// `area` takes two arguments, and the call passes one.
// refuses: E0701: 7, 20
fn main() -> Int = area(6)
