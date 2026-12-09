mod Main

record Counter { count: Int, step: Int }
record NoPath { to: Int }

// ANCHOR: steps
// bump writes the Counter it takes.
fn bump(mut c: Counter) -> Int {
    mut c.count with c.count + c.step;
    c.count
}

fn find(key: Int) -> Counter or NoPath =
    if key > 5 { NoPath { to: key } } else { Counter { count: key, step: 10 } }
// ANCHOR_END: steps

// ANCHOR: after
// `slot |> bump` lends the Counter inside slot to bump, which writes it where it lies. When slot holds a NoPath, bump
// is skipped and nothing is written.
fn after(key: Int) -> Int {
    let mut slot: Counter or NoPath = find(key);
    let seen: Int or NoPath = slot |> bump;
    match slot {
    | c: Counter => c.count
    | p: NoPath => p.to
    }
}
// ANCHOR_END: after

// ANCHOR: main
// find(3) is a Counter of 3 that steps by 10, so slot holds 13 afterwards. find(7) is a NoPath to 7, which slot still
// holds. 13 + 7 is 20.
// returns: 20
fn main() -> Int = after(3) + after(7)
// ANCHOR_END: main
