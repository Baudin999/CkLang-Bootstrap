// float_convert — the A4 float WIDTH-CONVERSION stone (plan_values.md §3a/§10
// Phase A, the `f*` family's Conversion rung): the value turbofish `expr::<T>`
// — the universal pin applied to a value — converts a float value from its
// source width to a different target width. A `f64 -> f32` narrows via
// Cranelift's native `fdemote`, an `f32 -> f64` widens via `fpromote`, each a
// single instruction at the PRIMITIVE-OP tier — NOT a floor leaf, so the ISA
// row-set does NOT grow. Conversion selection is TYPE-DIRECTED (the source
// float width vs the pinned target width), never a `match type_name`.
//
// The proof chain. Every operand is an EXACTLY-representable dyadic float (12.0,
// 0.5 — exact in both f32 and f64), so every `==` is bit-deterministic and a
// round-trip is bit-exact:
//
//   1. narrow      `n = a::<f32>`  (12.0 f64 -> f32),  n == 12.0::<f32>  proves `fdemote`.
//   2. widen+round  `b = n::<f64>` (n f32 -> f64),      b == 12.0         proves `fpromote`
//      AND the f64 -> f32 -> f64 round-trip returns the original bit-exact.
//   3. narrow again `hn = half::<f32>` (0.5 f64 -> f32), hn == 0.5::<f32>  a second `fdemote`.
//
// A same-width comparison throughout (`n` (f32) vs `12.0::<f32>`; `b` (f64) vs
// `12.0`) so a mis-width would break the compare, not silently succeed. All
// three true -> exit 42; each failure a distinct non-42 code. A wrong direction
// (fdemote<->fpromote) or a smeared word breaks a different check. Gated by
// `ck_driver/tests/float_convert_run.rs`.
//
// Widths are MANIFEST via the literal default + turbofish pin (`12.0` is f64,
// `a::<f32>` is f32), so no `let` type annotation is needed — an annotated
// run-path `let` is a separate pre-existing codegen gap (it fails for `Int`
// too), outside A4.

mod Main

fn main() -> Int {
  let a = 12.0;
  let n = a::<f32>;
  let b = n::<f64>;
  let half = 0.5;
  let hn = half::<f32>;
  match n == 12.0::<f32> {
    true -> match b == 12.0 {
      true -> match hn == 0.5::<f32> {
        true -> 42
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
