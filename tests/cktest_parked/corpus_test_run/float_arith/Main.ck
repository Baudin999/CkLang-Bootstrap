// float_arith — the A3 float literal + arithmetic stone (plan_values.md §3a/§10
// Phase A, the `f*` family's Literal + arithmetic rung): a `FloatLit` lowers via
// the one generic scalar-word path, and `+ - * / == <` lower to Cranelift's
// native `fadd`/`fsub`/`fmul`/`fdiv`/`fcmp` at the PRIMITIVE-OP tier — the same
// tier as integer `IntOp -> iadd`, NOT a floor leaf, so the ISA row-set does
// NOT grow. Float op selection is TYPE-DIRECTED (an operand is a float width),
// the identical mechanism the integer-scalar fold already uses — never a
// `match type_name`.
//
// The proof chain (mirrors u8_roundtrip: a full-width `==` in a `match`, not
// exit-code arithmetic which truncates to 8 bits). Every operand is an
// EXACTLY-representable dyadic float, so each `==` is bit-deterministic — never
// a rounding value like `0.1 + 0.2`:
//
//   1. `sum  = 2.0 + 2.0 == 4.0`   proves `fadd`.
//   2. `diff = 4.0 - 1.5 == 2.5`   proves `fsub`.
//   3. `prod = 3.0 * 0.5 == 1.5`   proves `fmul`.
//   4. `quot = 1.0 / 4.0 == 0.25`  proves `fdiv` (and `fdiv` folds — unlike the
//      integer path, floats have a native divide).
//   5. `quot < 1.0` (0.25 < 1.0)   proves ordered `fcmp` (`<`).
//
// All five true -> exit 42. A broken op or a smeared word breaks a different
// check. Gated by `ck_driver/tests/float_arith_run.rs`.

mod Main

fn main() -> Int {
  let sum = 2.0 + 2.0;
  let diff = 4.0 - 1.5;
  let prod = 3.0 * 0.5;
  let quot = 1.0 / 4.0;
  match sum == 4.0 {
    true -> match diff == 2.5 {
      true -> match prod == 1.5 {
        true -> match quot == 0.25 {
          true -> match quot < 1.0 {
            true -> 42
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
