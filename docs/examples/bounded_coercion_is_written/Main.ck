mod Main

// A literal self-types to its CONTENT width, so `"hi"` is `String<2>` — and
// the bare alias `String` is `String<64>`. Two different types, and the
// boundary between them is crossed the same way a scalar's is: in writing.
fn greet(s: String) -> Int = 7

// The same law over a `List`, whose bound is likewise type-level only.
fn eight(xs: List<Int, 8>) -> Int = 35

fn main() -> Int {
   let hi: String<2> = "hi";
   let two: List<Int, 2> = [1, 2];
   let a = greet((hi)::String);
   let b = eight((two)::List<Int, 8>);
   a + b
}
