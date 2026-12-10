mod Main

// No module provides Sensor, so nothing would answer the call.
// refuses: E0503: 5, 34
fn main() effect Sensor -> Int = Sensor::read(1)
