mod Main

// A sample: a level and a flag, 4 bytes and 1 byte.
record Sample { level: i32, high: Bool }

// The last three samples a probe took.
record Window { samples: List<Sample, size: 3>, levels: List<i16, size: 4> }

const window: Window = Window {
    samples: [Sample { level: 40, high: false }, Sample { level: 2, high: true }],
    levels: [7]
};

// Two samples are filled and one level: 2 * 20 + 2 * 1 is 42.
// returns: 42
fn main() -> Int = (window.samples.pos() * 20) + (window.levels.pos() * 2)
