mod Main

record Counter { count: Int, step: Int }
record NoPath { to: Int }

fn bump(mut c: Counter) -> Int {
    mut c.count with c.count + c.step;
    c.count
}

fn keep(c: Counter) -> Counter = c

fn find(key: Int) -> Counter or NoPath =
    if key > 5 { NoPath { to: key } } else { Counter { count: key, step: 10 } }

// refuses: E0788: 25, 5
// refuses: E0787: 29, 51
// refuses: E0944: 32, 30
// refuses: E0944: 37, 5

// ANCHOR: walls
// A plain let is no place to write.
fn plain() -> Int or NoPath {
    let slot: Counter or NoPath = find(3);
    slot |> bump
}

// A parameter without mut is no place to write.
fn param(d: Counter or NoPath) -> Int or NoPath = d |> bump

// A call's answer lies in no place the code may write.
fn made() -> Int or NoPath = find(3) |> bump

// What reaches a later step is the answer of the step before.
fn later() -> Int or NoPath {
    let mut slot: Counter or NoPath = find(3);
    slot |> keep |> bump
}
// ANCHOR_END: walls

fn main() -> Int = 0
