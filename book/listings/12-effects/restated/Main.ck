mod Main

fn warm() effect Sensor -> Bool = Sensor::read(1) >= 20

// ANCHOR: report
// report calls warm, not an operation of Sensor: its row names an effect its own body never uses.
// refuses: E0509: 8, 20
fn report() effect Sensor -> Int {
    if warm() {
        1
    } else {
        0
    }
}
// ANCHOR_END: report

fn main() -> Int = report()
