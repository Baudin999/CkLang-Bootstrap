mod Main

// 3 kilometers are 3000 meters, and 3000 / 1000 is 3: 3000 + 3 is 3003, whose low 8 bits are 187.
// returns: 3003
fn main() -> Int = Units::meters(3) + Units::meters(3) / Units::per_km
