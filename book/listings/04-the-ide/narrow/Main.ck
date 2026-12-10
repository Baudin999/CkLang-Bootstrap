mod Main

// A level as one byte. Not every Int is a u8, so every call must pass one that is.
fn level(reading: Int) -> u8 = reading::<u8>

// The test lets only readings of 300 or more reach level, and no u8 holds them.
// refuses: E0840: 12, 27
fn loudest(readings: List<Int, size: 4>) -> Int {
    let mut top: Int = 0;
    for reading in readings {
        if reading >= 300 {
            mut top with (level(reading))::<Int>;
        }
    }
    top
}

fn main() -> Int = loudest([1, 2, 3, 4])
