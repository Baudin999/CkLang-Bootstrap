mod Main

// ANCHOR: width
// `where T is i32 or i64` lets T be one of two types. The match tests which one t is, and each call keeps its one arm.
fn width<T>(t: T)
    where T is i32 or i64
    -> Int {
    match t {
    | i32 => 32
    | i64 => 64
    }
}
// ANCHOR_END: width

// ANCHOR: main
// returns: 96
fn main() -> Int = width(1::<i32>) + width(1::<i64>)
// ANCHOR_END: main
