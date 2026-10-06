mod Main

// An operator over known values is a known value, and its exact answer must
// fit the type the operator computes in. 2^63 is not an Int and 300 is not a
// byte, so each add below is refused with E0764 where it stands, with no slot
// to coerce into. The `::` of a known value is known too: 250 plus 10 is 260.
const LIMIT: Int = 250;

fn main() -> Int {
   let word = 9223372036854775807 + 1;
   let byte = 200::u8 + 100::u8;
   let cast = (LIMIT)::u8 + 10::u8;
   42
}
