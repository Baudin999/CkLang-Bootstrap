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
// is skipped and nothing is written. The chain's answer and the place agree: both read the same count.
fn after(key: Int) -> Int {
    let mut slot: Counter or NoPath = find(key);
    let said: Int or NoPath = slot |> bump;
    let written: Int = match slot {
    | c: Counter => c.count
    | p: NoPath => p.to
    };
    let answered: Int = match said {
    | n: Int => n
    | p: NoPath => p.to
    };
    written + answered
}
// ANCHOR_END: after

// ANCHOR: main
// find(3) is a Counter of 3 that steps by 10: slot holds 13 afterwards and bump answered 13, so after(3) is 26. find(7)
// is a NoPath to 7, which slot still holds and which skipped bump, so after(7) is 7 + 7. 26 + 14 is 40.
// returns: 40
fn main() -> Int = after(3) + after(7)
// ANCHOR_END: main
