mod Main

// The mock of Bench must answer every operation of Sensor.
// refuses: E0513: 5, 1
fn main() effect Sensor -> Int = Sensor::read(1)
