mod Main

// ANCHOR: widen
// Every i32 is an i64, so `::<i64>` widens and keeps the value.
fn wide(x: i32) -> i64 = x::<i64>
// ANCHOR_END: widen

// ANCHOR: narrow
// Not every Int is an i8, but the test before the narrowing keeps x from -128 to 127, so the proofs show it fits.
fn small(x: Int) -> i8 {
    if x >= -128 && x <= 127 {
        x::<i8>
    } else {
        0
    }
}
// ANCHOR_END: narrow

// -5 widens to -5, and 100 fits an i8: -5 + 100 is 95.
// returns: 95
fn main() -> Int = wide((-5)::<i32>) + small(100)::<Int>
