mod Main

// `::` converts within a scalar class and never across one. An integer
// becomes a float through `Convert`, so each of the first three lines is
// E0702, the refusal the annotated `let` gives the same crossing. The last
// line stays in the integral class and is accepted.
fn one() -> Int = 1

fn main() -> Int {
   let f = (one())::f64;
   let g = 7::f64;
   let t = (true)::Int;
   let b = (one())::u8;
   42
}
