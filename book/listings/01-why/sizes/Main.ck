mod Main

// The last four altitudes a probe measured, and how many of them it has measured so far.
record Track { altitudes: List<i32, size: 4>, measured: Int }

const empty: Track = Track { altitudes: [], measured: 0 };

// No altitude is measured yet.
// returns: 0
fn main() -> Int = empty.measured
