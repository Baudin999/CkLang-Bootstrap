mod Main

// ANCHOR: steps
record NoPath { from: Int, to: Int }
record Trip { km: Int, legs: Int }

fn distance(to: Int) -> Int or NoPath =
    if to > 5 { NoPath { from: 1, to: to } } else { to * 10 }

fn double(km: Int) -> Int = km * 2

fn fare(t: Trip) -> Int = t.km + 5 * t.legs

fn scale(k: Int, km: Int) -> Int = k * km
// ANCHOR_END: steps

// ANCHOR: route
// double takes an Int, so the Int side goes in. A NoPath skips the step and is the chain's answer: the chain is
// `Int or NoPath`.
fn route(to: Int) -> Int or NoPath = distance(to) |> double
// ANCHOR_END: route

// ANCHOR: plan
// A lambda is a step too: its parameter's type picks the side. Here it turns the distance into the Trip that fare
// takes. A lambda's body ends at the next `|>`, so it needs no parentheses.
fn plan(to: Int) -> Int or NoPath =
    distance(to)
    |> (km: Int) => Trip { km: km, legs: 2 }
    |> fare
// ANCHOR_END: plan

// ANCHOR: scaled
// A step takes one value. A function of two parameters becomes a step through a lambda.
fn tripled(to: Int) -> Int or NoPath = distance(to) |> (km: Int) => scale(3, km)
// ANCHOR_END: scaled

// ANCHOR: value
// A value that is no union is one side: `4 |> double` is `double(4)`.
fn eight() -> Int = 4 |> double
// ANCHOR_END: value

// ANCHOR: main
// route(3) is 60 and route(7) the NoPath to 7. plan(2) is the Trip of 20 km and 2 legs, whose fare is 30.
// tripled(1) is 30. 60 + 7 + 30 + 8 + 30 is 135.
// returns: 135
fn main() -> Int {
    let near: Int = match route(3) {
    | km: Int => km
    | NoPath => 0
    };
    let far: Int = match route(7) {
    | Int => 0
    | p: NoPath => p.to
    };
    let cost: Int = match plan(2) {
    | n: Int => n
    | NoPath => 0
    };
    let thrice: Int = match tripled(1) {
    | n: Int => n
    | NoPath => 0
    };
    near + far + cost + eight() + thrice
}
// ANCHOR_END: main
