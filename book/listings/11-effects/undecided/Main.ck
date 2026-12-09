mod Main

// Bench and Field both provide Sensor, and no config chooses one.
// refuses: E0504: 5, 34
fn main() effect Sensor -> Int = Sensor::read(1)
