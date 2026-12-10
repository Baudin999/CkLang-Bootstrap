mod Main

// ANCHOR: checked
// `Int::checked(e)` answers e, or the IntegerBound of the claim of its arithmetic that failed: a divisor of 0 is
// DivideByZero.
fn share(total: Int, people: Int) -> Int or IntegerBound = Int::checked(total / people)

// Writes the share, or the hint of the bound that failed.
fn tell(total: Int, people: Int) effect Console -> Unit {
    match share(total, people) {
    | n: Int => Console::line(n.show())
    | e: IntegerBound => Console::line(e.hint())
    }
}
// ANCHOR_END: checked

// ANCHOR: cut
// 200 + 100 is past the u8's 255. `wrap` cuts it modulo 256, to 44; `clamp` cuts it to the side it passed, 255.
fn wrapped(a: u8, b: u8) -> u8 = u8::wrap(a + b)

fn clamped(a: u8, b: u8) -> u8 = u8::clamp(a + b)
// ANCHOR_END: cut

// 12 shared by 4 is 3; by 0 it is DivideByZero, whose hint is the line below. 255 - 44 is 211.
// prints: 3
// prints: the divisor is 0
// returns: 211
fn main() -> Int {
    tell(12, 4);
    tell(12, 0);
    let wrap: Int = wrapped(200, 100)::<Int>;
    let clamp: Int = clamped(200, 100)::<Int>;
    clamp - wrap
}
