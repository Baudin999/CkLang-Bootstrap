mod Main

// A value the compiler knows, a literal or a fold over literals and consts,
// must fit the type it is coerced into. 258 does not fit a byte, so both
// spellings of the one coercion refuse it, with E0764. Neither holds 2. A
// list literal's element is held to the same law, on its own span, and so is
// a sum the const fold settles, and so is a negation: -1 is not a byte.
const LIMIT: Int = 250;

fn main() -> Int {
   let slotted: u8 = 258;
   let written = 258::u8;
   let folded = (LIMIT + 6)::u8;
   let listed: List<byte, 2> = [258, 1];
   let negated: u8 = -1;
   let pinned = -1::u8;
   42
}
