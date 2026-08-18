mod Main

// `++` sums the operand bounds, so this is a `String<128>`. Its CONTENT is four
// bytes and would fit `String<64>` easily — but the compiler cannot read
// content, and the measure it has is the bound. Narrowing is refused.
fn main() -> Int {
   let a: String = "ab";
   let b: String = "cd";
   let narrowed = (a ++ b)::String;
   42
}
