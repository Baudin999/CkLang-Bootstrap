mod Main

// docs/03-types.md: a conversion carries a value its target holds. The compiler
// does not know `n`, so the running binary checks it, and 300 raises
// `IntegerBound::Overflow` where the machine would keep the low byte, 44.
fn main() -> Int {
   let n: Int = 300;
   let b: i8 = (n)::i8;
   (b)::Int
}
