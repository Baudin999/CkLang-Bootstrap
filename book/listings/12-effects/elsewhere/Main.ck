mod Main

// config.prod.ck chooses Field, but ckc reads only config.dev.ck, and there is none.
// refuses: E0504: 5, 34
fn main() effect Sensor -> Int = Sensor::read(1)
