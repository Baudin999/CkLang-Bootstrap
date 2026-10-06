mod Main

// A list literal coerces element by element. Every element of `[1, 2, 3, 4]`
// fits a byte, so the `::` spelling accepts it exactly as the annotated `let`
// does, and the buffer is laid out one byte per element.
fn main() -> Int {
   let written = [1, 2, 3, 4]::List<byte, 4>;
   let slotted: List<byte, 4> = [1, 2, 3, 4];
   (written[2])::Int
}
