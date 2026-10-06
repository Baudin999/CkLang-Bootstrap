mod Main

// A literal self-types to its CONTENT width, so `"hi"` is `String<2>` — and
// the bare alias `String` is `String<64>`. Two different types, and the
// boundary between them is crossed the same way a scalar's is: in writing.
fn greet(s: String) -> Int = 7

// The same law over a `List`, whose bound is likewise type-level only.
fn eight(xs: List<Int, 8>) -> Int = 35

// The receivers the coercion folds onto WITHOUT grouping: a name, a field, an
// index, and a call. `expr::Type` is the surface; the parentheses in the older
// spelling were never part of it.
record Tag { text: String<2> }

fn made() -> String<2> = "hi"

fn main() -> Int {
   let hi: String<2> = "hi";
   let two: List<Int, 2> = [1, 2];
   let t: Tag = Tag { text: "hi" };
   let many: List<String<2>, 2> = ["hi", "yo"];
   let a = greet(hi::String);
   let b = eight(two::List<Int, 8>);
   let c = greet(t.text::String);
   let d = greet(many[0]::String);
   let e = greet(made()::String);
   // …and the GROUPED spelling, which is what a `.` after the target needs.
   let f: u64 = (two::List<Int, 8>).len();
   ((a + b) + (c + d)) + e
}
