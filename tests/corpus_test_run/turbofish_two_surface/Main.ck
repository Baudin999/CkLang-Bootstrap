// turbofish_two_surface — both §1b turbofish surfaces in one runtime-tested app.
//
// The `::` after a value carries TWO operators, told apart by the first
// character (`plan_values_02.md` §1b, the turbofish slice):
//   • letter-led COERCION `<value>::Type` — converts the value into the named
//     target (`n::usize`, `byte::Int`); the §1.4 coercion surface.
//   • angle SPECIALIZATION `x::<T>` — fills a still-open generic of a head `x`
//     already has (`id::<Int>(…)`, the call-site pin); never changes the value.
//
// It ALSO pins debt #25 (SOUNDNESS): the `i64 → usize → i64` roundtrip is a
// same-width (8-byte) identity, so `back` must survive as 511 unchanged — a
// silent miscompile of that conversion would flip the exit code off 42. The
// byte narrow carries 255, which the byte holds: since V5 a run-time
// conversion refuses a value its target does not hold (511 would raise
// `IntegerBound::Overflow`, cell `a_run_time_narrowing_past_the_byte_raises`).
//
// Structured like `int_convert`: every intermediate stays a scalar SSA local
// and the answer returns through a `match` over literals (no narrow int crosses
// the fn boundary, B2), exit 42 iff every surface behaved.

mod Main

fn id<T>(x: T) -> T { x }

fn main() -> Int {
  let n = 511;
  let w = n::usize;       // COERCION: i64 -> usize (debt #25, same-width identity)
  let back = w::Int;      // COERCION: usize -> i64  (roundtrip, still 511)
  let top = 255;
  let byte = top::u8;     // COERCION: i64 -> u8      (narrow, 255 fits)
  let wide = byte::Int;   // COERCION: u8 -> i64      (widen back to 255)
  let spec = id::<Int>(back);   // SPECIALIZATION: pin the generic type param
  match spec == 511 {
    true -> match wide == 255 {
      true -> 42
      false -> 2
    }
    false -> 1
  }
}
