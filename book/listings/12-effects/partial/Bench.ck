mod Bench provides Sensor

// ANCHOR: mock
// The mock answers `read` but not `calibrate`.
mock {
    fn read(channel: Int) -> Int = 15
}
// ANCHOR_END: mock

fn read(channel: Int) -> Int = 21

fn calibrate(offset: Int) -> Unit {}
