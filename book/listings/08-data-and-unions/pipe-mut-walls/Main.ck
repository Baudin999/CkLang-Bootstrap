mod Main

record Counter { count: Int, step: Int }
record NoPath { to: Int }

fn bump(mut c: Counter) -> Int {
    mut c.count with c.count + c.step;
    c.count
}

fn find(key: Int) -> Counter or NoPath =
    if key > 5 { NoPath { to: key } } else { Counter { count: key, step: 10 } }

// refuses: E0788: 29, 5
// refuses: E0788: 34, 10
// refuses: E0787: 38, 51
// refuses: E0787: 40, 41
// refuses: E0944: 43, 30
// refuses: E0944: 45, 30
// refuses: E0944: 50, 5
// refuses: E0944: 55, 10

// ANCHOR: walls
fn keep(c: Counter) -> Counter = c

// A plain let is no place to write. The call beside it is refused the same way.
fn plain() -> Int or NoPath {
    let slot: Counter or NoPath = find(3);
    slot |> bump
}

fn plain_call() -> Int {
    let c: Counter = Counter { count: 1, step: 1 };
    bump(c)
}

// A parameter without mut is no place to write.
fn param(d: Counter or NoPath) -> Int or NoPath = d |> bump

fn param_call(c: Counter) -> Int = bump(c)

// A call's answer lies in no place the code may write.
fn made() -> Int or NoPath = find(3) |> bump

fn made_call() -> Int = bump(Counter { count: 1, step: 1 })

// What reaches a later step is the answer of the step before.
fn later() -> Int or NoPath {
    let mut slot: Counter or NoPath = find(3);
    slot |> keep |> bump
}

fn later_call() -> Int {
    let mut c: Counter = Counter { count: 1, step: 1 };
    bump(keep(c))
}
// ANCHOR_END: walls

fn main() -> Int = 0
