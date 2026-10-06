mod Main

// A String<N> is a List<byte, N>: `s[0]` reads its first byte the way `xs[0]`
// reads a list's first element, and a string binds where a list of byte is
// expected. "hi" is 104 then 105, so main answers 209.
fn main() -> Int {
   let s: String<8> = "hi";
   let bytes: List<byte, 8> = s;
   (s[0])::Int + (bytes[1])::Int
}
