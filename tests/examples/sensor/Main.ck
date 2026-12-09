mod Main

// The config chooses the Bench for Probe. Over ticks 0 to 5 it reads 100, 105, up to 125 at tick 5: the peak is 125,
// which main writes and answers.
// prints: 125
// returns: 125
fn main() effect Console -> Int {
    let peak: Int = Monitor::peak(6);
    Console::line(peak.show());
    peak
}
