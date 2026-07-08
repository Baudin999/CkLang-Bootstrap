// float_convert — the A4/A4c float WIDTH-CONVERSION stone (plan_values.md
// §3a/§10 Phase A, the `f*` family's Conversion rung): the value turbofish
// `expr::<T>` — the universal pin applied to a value — converts a float value
// from its source width to a different target width. A `f64 -> f32` narrows via
// Cranelift's native `fdemote`, an `f32 -> f64` widens via `fpromote`, each a
// single instruction at the PRIMITIVE-OP tier — NOT a floor leaf, so the ISA
// row-set does NOT grow. Conversion selection is TYPE-DIRECTED (the source
// float width vs the pinned target width), never a `match type_name`. The pin
// uses the canonical LOWERCASE scalar spelling (`::<f32>` / `::<f64>`; A4c).
//
// A4c note — this gate cannot pass TRIVIALLY. The pre-A4c weak version used
// only exactly-representable dyadic floats (12.0, 0.5), so a f64->f32->f64
// round-trip was bit-exact WHETHER OR NOT any conversion ran: with the
// lowercase `::<f32>` silently folding to identity (the defect), everything
// stayed f64 and `12.0 == 12.0` passed with NO `fdemote`/`fpromote` ever
// emitted. This version pins the proof on a value that is INEXACT in f32.
//
// The proof chain. `0.1` is NOT representable in f32 (its nearest f32 is
// 0.100000001490…, a different real from the f64 0.1):
//
//   1. narrow-correctness  `n == 0.1::<f32>`  — `n = a::<f32>` (0.1 f64 -> f32)
//      equals the pinned f32 literal `0.1::<f32>`. Both are the SAME f32
//      rounding of 0.1, so a real `fdemote` makes this TRUE — and an identity
//      (non-converting) fold would ALSO make it true, so this alone is weak;
//      it is the *positive* half that proves the narrow lands the right f32.
//   2. round-trip LOSES precision  `b == 0.1`  — `b = n::<f64>` widens the f32
//      back to f64. If the narrow REALLY happened, `b` is the widened
//      0.100000001490… which is NOT the f64 `0.1`, so `b == 0.1` is **FALSE**.
//      This is the load-bearing check: under the old identity-fold defect `b`
//      would still be the original f64 `0.1` and this would be TRUE — the exit
//      code would be 2, not 42. FALSE here PROVES the conversion is genuine.
//   3. exact round-trip is preserved  `eb == 0.5`  — `0.5` IS exact in f32, so
//      `0.5 -> f32 -> f64` is bit-exact and `eb == 0.5` is **TRUE**. This
//      discriminates the other direction: a conversion that corrupted every
//      value (not just the inexact one) would break this. So the gate needs a
//      TRUE round-trip AND a FALSE one — it cannot be satisfied by "always
//      identity" (fails #2) nor by "always corrupt" (fails #1 and #3).
//
// Check 1 TRUE, check 2 FALSE, check 3 TRUE -> exit 42; each other outcome a
// distinct non-42 code. Gated by `ck_driver/tests/float_convert_run.rs`.
//
// Widths are MANIFEST via the literal default + turbofish pin (`0.1` is f64,
// `a::<f32>` is f32), so no `let` type annotation is needed — an annotated
// run-path `let` is a separate pre-existing codegen gap, outside A4.

mod Main

fn main() -> Int {
  let a = 0.1;
  let n = a::<f32>;
  let b = n::<f64>;
  let e = 0.5;
  let en = e::<f32>;
  let eb = en::<f64>;
  match n == 0.1::<f32> {
    true -> match b == 0.1 {
      false -> match eb == 0.5 {
        true -> 42
        false -> 3
      }
      true -> 2
    }
    false -> 1
  }
}
