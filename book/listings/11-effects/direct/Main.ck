mod Main

// The bench reads 21 degrees on channel 1.
// returns: 21
fn main() effect Sensor -> Int = Sensor::read(1)
