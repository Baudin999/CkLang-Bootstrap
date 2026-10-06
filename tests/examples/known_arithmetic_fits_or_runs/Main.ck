mod Main

// 100 plus 100 is 200, which a byte holds, so the known add is accepted and
// reads back 200. Inside `add` the operands are parameters, which the compiler
// does not know, so the add is checked at run time: 300 is no byte, and the
// program raises `IntegerBound::Overflow` and exits 101 (chapter 6).
fn add(a: u8, b: u8) -> u8 = a + b

fn main() -> Int {
   let fits = 100::u8 + 100::u8;
   (fits)::Int + (add(200::u8, 100::u8))::Int
}
