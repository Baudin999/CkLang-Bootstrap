mod Main

// ANCHOR: distance
// The error: no road leads from `from` to `to`.
record NoPath { from: Int, to: Int }

// The distance from one town to another, or NoPath. Each branch answers a value of one side.
fn distance(from: Int, to: Int) -> Int or NoPath =
    if to > 5 { NoPath { from: from, to: to } } else { (to - from) * 10 }
// ANCHOR_END: distance

// ANCHOR: hops
// The match has no name for its subject, so `km: Int` binds the Int side. The arm `NoPath` takes the other side.
fn hops(to: Int) -> Int =
    match distance(1, to) {
    | km: Int => km
    | NoPath => 0
    }
// ANCHOR_END: hops

// ANCHOR: named
// The subject has a name, so the arm names the side alone, and inside it `r` is that side: the Int in the first arm,
// the NoPath, whose fields it reads, in the second.
fn describe(r: Int or NoPath) -> Int =
    match r {
    | Int => r
    | NoPath { to } => 0 - to
    }
// ANCHOR_END: named

// ANCHOR: is
// `is` tests a side as an arm does, and narrows the name in each branch.
fn reached(r: Int or NoPath) -> Bool = if r is Int { r > 0 } else { false }
// ANCHOR_END: is

// ANCHOR: main
// distance(1, 4) is 30 and distance(1, 9) is NoPath to 9: hops(4) is 30, describe(far) is -9, and hops(9) is 0.
// 30 - 9 + 0 is 21, and the near one is reached.
// returns: 21
fn main() -> Int {
    let near: Int or NoPath = distance(1, 4);
    let far: Int or NoPath = distance(1, 9);
    if reached(near) && !reached(far) { hops(4) + describe(far) + hops(9) } else { 0 }
}
// ANCHOR_END: main
