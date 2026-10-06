mod Main

// A `let` annotation is a written target, so it coerces within a class and
// refuses across one. Text, truth, integers and floats are four classes; each
// line below crosses one and is E0702, the code a wrong-typed argument gets.
// The last line stays in one class and fits, so it is accepted.
fn main() -> Int {
   let n: Int = "hi";
   let b: Bool = 1;
   let s: String = 7;
   let f: f64 = 1;
   let x: u8 = 7;
   42
}
