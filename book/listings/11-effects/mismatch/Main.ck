mod Main

// Bench's `read` is not the operation it provides.
// refuses: E0965: 5, 4
fn main() effect Sensor -> Int = Sensor::read(1)
