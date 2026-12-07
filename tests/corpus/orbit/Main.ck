mod Main

// The space station's orbit, 6771 km from the centre of the Earth, takes 5544 whole seconds, about 92 minutes.
// returns: 5544
fn main() -> Int = Orbit::whole(Orbit::period(6771000.0))
