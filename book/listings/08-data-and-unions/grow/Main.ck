mod Main

record NoPath { from: Int, to: Int }

// ANCHOR: survey
// A town's gate may be closed.
record Closed { gate: Int }

// The distance from town 1, or NoPath past town 5.
fn distance(to: Int) -> Int or NoPath =
    if to > 5 { NoPath { from: 1, to: to } } else { to * 10 }

// A survey answers what distance answers, or Closed. `::<T>` puts the two-sided union into the three-sided one, which
// holds each of its sides, so it loses nothing.
fn survey(to: Int) -> Int or NoPath or Closed =
    if to > 20 { Closed { gate: to } } else { distance(to)::<Int or NoPath or Closed> }
// ANCHOR_END: survey

// ANCHOR: order
// A union is the set of its sides: `Closed or NoPath or Int` is the same type.
fn score(r: Closed or NoPath or Int) -> Int =
    match r {
    | km: Int => km
    | NoPath => 1
    | Closed => 2
    }
// ANCHOR_END: order

// survey(3) is 30, survey(8) NoPath and survey(30) Closed: 30 + 1 + 2 is 33.
// returns: 33
fn main() -> Int = score(survey(3)) + score(survey(8)) + score(survey(30))
