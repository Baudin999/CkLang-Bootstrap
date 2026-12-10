mod Main

// The config chooses Field, which reads 4 degrees, where Bench would read 21.
// returns: 4
fn main() effect Sensor -> Int = Sensor::read(1)

// The config chooses the provider, and a test's run calls that provider's mock. Field has none, so the test's run
// calls Field's own `read`. Bench's mock, which would read 15, is not the one chosen.
test fn the_field_reads_four() -> Unit = Assert::that(main() == 4)
