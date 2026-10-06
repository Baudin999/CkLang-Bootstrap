mod Main

// An integer operator answers a value of its type, or it raises
// `IntegerBound::Overflow`. `twice(4611686018427387904)` is 2^63, which no
// `Int` holds; a wrapping multiply would answer -2^63 and the program would
// exit 7. The raise is trappable, so `main` answers 42 from the handler.
// `1 << 63` is a bit pattern, the sign bit, and refuses nothing.

fn twice(a: Int) -> Int = a * 2

fn shl(a: Int, n: Int) -> Int = a << n

fn main() -> Int {
  trap(e: IntegerBound) {
    42
  }
  let top = shl(1, 63);
  let r = twice(4611686018427387904);
  match (r < 0) || (top > 0) { true -> 7, false -> 9 }
}
