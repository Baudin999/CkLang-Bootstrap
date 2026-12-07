mod Main

// The space station's distance from the centre of the Earth, in metres.
const station: f64 = 6771000.0;

// The space station's orbit takes 5544 whole seconds, about 92 minutes. A period past the Int raises.
// returns: 5544
fn main() -> Int = Orbit::period(station).truncate()
