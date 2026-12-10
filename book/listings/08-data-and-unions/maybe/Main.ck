mod Main

// ANCHOR: maybe
// A value that may be missing. `Just<T>` is the record `Just { value: T }`, and `Nothing` holds no field.
data Maybe<T> { | Just<T> | Nothing }
// ANCHOR_END: maybe

// ANCHOR: or_else
// The value, or the fallback when there is none. `Just(v)` binds the one field, as `Just(5)` builds it.
fn or_else(m: Maybe<Int>, fallback: Int) -> Int =
    match m {
    | Just(v) => v
    | Nothing => fallback
    }
// ANCHOR_END: or_else

// ANCHOR: option
// The stdlib's Option is declared the same way, `data Option<T> { | Some<T> | None }`.
fn first_or_zero(o: Option<Int>) -> Int =
    match o {
    | Some(v) => v
    | None => 0
    }
// ANCHOR_END: option

// ANCHOR: main
// 5 is there, the second has none and falls back to 7, and Some(30) answers 30: 5 + 7 + 30 is 42.
// returns: 42
fn main() -> Int {
    let here: Maybe<Int> = Just(5);
    let gone: Maybe<Int> = Nothing;
    let some: Option<Int> = Some(30);
    or_else(here, 1) + or_else(gone, 7) + first_or_zero(some)
}
// ANCHOR_END: main
