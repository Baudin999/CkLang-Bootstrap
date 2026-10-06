mod Main

// `++` sums the operand bounds, so this is a `String<128>`. Its CONTENT is four
// bytes and would fit `String<64>` easily — but the compiler cannot read
// content, and the measure it has is the bound. Narrowing is refused.
//
// BOTH SURFACES, because they are one operation. The turbofish states the
// target after the expression; the annotated `let` states it before. Neither
// reads content, so neither can prove the narrowing, and both are E0715.
fn main() -> Int {
   let a: String = "ab";
   let b: String = "cd";
   let narrowed = (a ++ b)::String;
   let slotted: String = a ++ b;
   42
}
