mod Main

// The space station's distance from the centre of the Earth, in metres.
const station: f64 = 6771000.0;

// The space station's orbit takes 5544 whole seconds, about 92 minutes. A period no Int counts has no whole seconds to
// return, and main returns 0.
// returns: 5544
fn main() -> Int {
    match Orbit::whole_seconds(Orbit::period(station)) {
    | seconds: Int => seconds
    | Uncounted => 0
    }
}
