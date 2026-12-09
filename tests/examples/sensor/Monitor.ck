mod Monitor

// A monitor watches at most 16 ticks.
const watch: Int = 16;

fn peak(ticks: Int) effect Probe -> Int {
    let mut highest: Int = 0;
    let mut tick: Int = 0;
    while<watch> tick < ticks {
        let pressure: Int = Probe::read(tick);
        if pressure > highest {
            mut highest with pressure;
        }
        mut tick with tick + 1;
    }
    highest
}

// The mock answers 300 at the third tick alone, so that is the peak, and the monitor read the probe once a tick.
test fn the_peak_is_the_highest_reading() -> Unit {
    Assert::that(peak(5) == 300);
    Assert::that(Bench::mock.reads == 5)
}
