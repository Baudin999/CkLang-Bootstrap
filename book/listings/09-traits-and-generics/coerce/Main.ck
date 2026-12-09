mod Main

// ANCHOR: main
// `::<T>` converts a value into a type that holds every value of its own type exactly: a u8 into an Int, three slots
// into six, a String<5> into a String. 200 + 6 + 64 is 270.
// returns: 270
fn main() -> Int {
    let small: u8 = 200;
    let xs: List<Int, 3> = [1, 2, 3];
    let ys: List<Int, 6> = xs::<List<Int, 6>>;
    let word: String<5> = "hello";
    let text: String = word::<String>;
    small::<Int> + ys.len() + text.len()
}
// ANCHOR_END: main
