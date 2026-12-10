mod Main

// A hall on a floor plan, in whole metres, each side at most 255.
record Hall { width: u8, depth: u8 }

// The floor a hall covers, in square metres. main calls it from one place, so the compiler inlines it there.
fn floor(hall: Hall) -> Int = hall.width::<Int> * hall.depth::<Int>

// returns: 10
fn main() -> Int = floor(Hall { width: 2, depth: 5 })
