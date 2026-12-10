mod Main

// main reads the mock's state, which exists only in a test's run.
// refuses: E0517: 6, 11
fn main() -> Int {
    match Bench::mock.channels[0] {
    | Some(channel) => channel
    | None => 0
    }
}
