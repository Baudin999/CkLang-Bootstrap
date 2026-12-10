mod Bench provides Sensor

// ANCHOR: mock
// A test's run calls this mock in place of `read` below. It reads 15 degrees and keeps each channel it was asked for,
// the first four.
mock {
    let mut channels: List<Int, 4> = [];

    fn read(channel: Int) -> Int {
        match channels.append([channel]) {
        | Unit => {}
        | CollectionFull => {}
        }
        15
    }
}
// ANCHOR_END: mock

// ANCHOR: read
// The thermometer on the test bench reads 21 degrees on every channel.
fn read(channel: Int) -> Int = 21
// ANCHOR_END: read
