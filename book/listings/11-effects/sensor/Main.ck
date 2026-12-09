mod Main

// ANCHOR: warm
// Whether channel 1 reads at least 20 degrees. The body calls an operation of Sensor, so the row names it.
fn warm() effect Sensor -> Bool = Sensor::read(1) >= 20
// ANCHOR_END: warm

// ANCHOR: main
// The bench reads 21 degrees, which is warm: main answers 1. main calls no operation itself, so it has no row.
// returns: 1
fn main() -> Int {
    if warm() {
        1
    } else {
        0
    }
}
// ANCHOR_END: main

// ANCHOR: test
// The test's run calls the mock, which reads 15 degrees: not warm. The mock kept the one channel it was asked for.
test fn the_mock_reads_cold() -> Unit {
    Assert::that(!warm());
    Assert::that(Bench::mock.channels == [1])
}
// ANCHOR_END: test
