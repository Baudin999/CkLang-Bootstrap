mod Main

// ANCHOR: steps
record Seat { row: Int }
record Pass { gate: Int, row: Int }
record Full { seats: Int }

// A flight past 100 is sold out.
fn reserve(flight: Int) -> Seat or Full =
    if flight > 100 { Full { seats: flight } } else { Seat { row: flight } }

// A row past 50 cannot board.
fn board(s: Seat) -> Pass or Full =
    if s.row > 50 { Full { seats: s.row } } else { Pass { gate: 7, row: s.row } }
// ANCHOR_END: steps

// ANCHOR: fly
// Both steps can answer Full, and the chain's type names it once: `Pass or Full`.
fn fly(flight: Int) -> Pass or Full = reserve(flight) |> board
// ANCHOR_END: fly

// ANCHOR: rescue
// rescue names both sides of what board answers, so it takes both: recovering from the error is one more step.
fn rescue(p: Pass or Full) -> Int =
    match p {
    | pass: Pass => pass.gate * 100 + pass.row
    | full: Full => 1000 + full.seats
    }

// The Full that reserve answers leaves the chain at once: it never reaches rescue, which sees only the Full that board
// answers. The chain is `Int or Full`.
fn trip(flight: Int) -> Int or Full = reserve(flight) |> board |> rescue
// ANCHOR_END: rescue

// ANCHOR: main
// trip(12) is gate 7, row 12: 712. trip(60): board answers Full, which rescue turns into 1060. trip(200): reserve
// answers Full { seats: 200 }, which skips both steps. 712 + 1060 + 200 is 1972.
// returns: 1972
fn main() -> Int {
    let flights: List<Int, 3> = [12, 60, 200];
    let mut total: Int = 0;
    for flight in flights {
        let got: Int = match trip(flight) {
        | n: Int => n
        | f: Full => f.seats
        };
        mut total with total + got;
    }
    total
}
// ANCHOR_END: main

// ANCHOR: test
test fn a_sold_out_flight_never_boards() -> Unit {
    let sold: Pass or Full = fly(200);
    Assert::that(sold is Full)
}
// ANCHOR_END: test
