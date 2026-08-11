// floor_width_ops — the DIRECT width-coercion floor leaves
// (`Floor::ireduce`/`Floor::sextend`/`Floor::uextend`), each a pure 1:1 machine
// emission (the named opcode emitted verbatim through
// the `Format::Convert` strategy). Distinct from the value-level coercion law
// (`e::T` / `let x: T = e`, which rides the `ScalarConvert` node, `int_convert`):
// this stone pins the leaf functions themselves, `<From, To>`, so their target
// width is the leaf's RESULT type `To` — read off the FS4 width map by callee
// span, exactly as `fcvt_from_sint` reads its `To`.
//
// Discriminating, freestanding, exit 42:
//   • `ireduce::<Int, u8>(511)`  narrows i64 → the low byte: 511 & 0xFF = 255.
//   • `uextend::<u8, Int>(255)`  ZERO-extends the 0xFF byte back to i64 → 255.
//   • `ireduce::<Int, i8>(255)`  narrows 255 → a SIGNED byte: 0xFF as i8 = -1.
//   • `sextend::<i8, Int>(-1)`   SIGN-extends the 0xFF byte to i64 → -1.
//
// The 0xFF byte widened two ways — `uextend` → 255, `sextend` → -1 — is the
// whole point: it proves the two widen leaves are NOT interchangeable and that
// each emits its own opcode. Exit 42 holds only if all four conversions are the
// genuine machine op:
//   - a broken `ireduce` (identity) leaves 511, so `widened_u == 255` fails → 1;
//   - `uextend` mistaken for `sextend` yields -1, so `widened_u == 255` fails → 1;
//   - `sextend` mistaken for `uextend` yields 255, so `widened_s + 1 == 0`
//     fails → 2.
// Both checks TRUE → exit 42. Gated by `ck_driver/tests/floor_width_ops_run.rs`.

mod Main

fn main() -> Int {
  let narrow: u8     = Floor::ireduce::<Int, u8>(511);
  let widened_u: Int = Floor::uextend::<u8, Int>(narrow);
  let neg: i8        = Floor::ireduce::<Int, i8>(255);
  let widened_s: Int = Floor::sextend::<i8, Int>(neg);
  match widened_u == 255 {
    true -> match widened_s + 1 == 0 {
      true  -> 42
      false -> 2
    }
    false -> 1
  }
}
