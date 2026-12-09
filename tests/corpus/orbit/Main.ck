mod Main

// The space station's distance from the centre of the Earth, in metres.
const station: f64 = 6771000.0;

// What main answers for a period no Int counts in whole seconds: one past the Int, or no number.
const uncounted: Int = -1;

// The space station's orbit takes 5544 whole seconds, about 92 minutes.
// returns: 5544
fn main() -> Int {
    let period: f64 = Orbit::period(station);
    if period >= 0.0 && period < 9223372036854775808.0 { period.truncate() } else { uncounted }
}
