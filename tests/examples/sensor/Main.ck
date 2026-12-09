mod Main

// The config chooses the Bench for Probe. Over ticks 0 to 5 it reads 100, 105, up to 125 at tick 5: the peak is 125.
// returns: 125
fn main() -> Int = Monitor::peak(6)
