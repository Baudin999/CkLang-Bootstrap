mod Main

fn ints() -> List<Int, 4> {
   let xs: List<Int, 4> = [1, 2, 3, 4];
   xs
}

// A list VALUE is a descriptor over a buffer laid out at its own element
// type. No operation converts it, so a slot of another element type refuses
// it, E0765, on both spellings. Only a literal coerces, element by element.
fn main() -> Int {
   let slotted: List<byte, 4> = ints();
   let written = ints()::List<byte, 4>;
   42
}
