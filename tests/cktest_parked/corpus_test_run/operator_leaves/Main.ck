// operator_leaves — the plan_operators.md §7 POSITIVE conformance matrix,
// proven THROUGH THE OPERATOR GLYPHS (never a qualified `Trait::method` call,
// unlike `qualified_trait_call`/`int_float_add`): `a / b`, `a % b`, `a < b`,
// `a >> n`, `a ^ b`, `a + b` desugar via the declared `Operators.ck` table to
// their trait method, resolve the unique impl by the operand pair, and reach
// the exact `Floor` leaf the matrix names. This also closes tracked debt #51
// (`plan_route_parsing.md`, handoff.md #51): `%`/`/` are now exercised
// end-to-end through the operators, not merely trait-dispatched in isolation.
//
// Every check below is picked so the SIGNED and UNSIGNED leaves are
// numerically DISCRIMINATING — the bit pattern each operand carries would
// produce a DIFFERENT result under the wrong leaf, so a mis-selected opcode
// (e.g. `udiv` where `sdiv` was due) flips the exit code, it does not merely
// "still compile":
//
//   1. `i32 / i32`  -> `sdiv`   `-7 / 2 == -3`            (truncates toward 0;
//      reinterpreting -7's bits as unsigned and `udiv`-ing would give
//      2147483644, not -3).
//   2. `u32 / u32`  -> `udiv`   `4000000000 / 2 == 2000000000` (reinterpreting
//      those bits as signed and `sdiv`-ing would give -147483648).
//   3. `i32 % i32`  -> `srem`   `-7 % 2 == -1`             (sign-of-dividend;
//      `urem` on the same bits gives 1).
//   4. `u32 % u32`  -> `urem`   `4000000000 % 3 == 1`      (`srem` on the same
//      bits gives 0).
//   5. `i32 < i32`  -> `slt`    `-7 < 2 == true`            (`ult` on the same
//      bits gives false: as u32, -7 is 4294967289).
//   6. `u32 < u32`  -> `ult`    `4000000000 < 10 == false`  (`slt` on the same
//      bits gives true: as i32, 4000000000 is -294967296).
//   7. `i32 >> i32` -> `sshr`   `-8 >> 1 == -4`             (arithmetic,
//      sign-extends; `ushr` on the same bits gives 2147483644).
//   8. `u32 >> u32` -> `ushr`   `2147483648 >> 1 == 1073741824` (logical,
//      zero-fills; `sshr` on the same bits — i32::MIN — gives -1073741824).
//   9. `i32 ^ i32`  -> `bxor`   `12 ^ 10 == 6`              (`^` is bitwise
//      xor, precedence 3 — never `pow`).
//  10. `i8 + f32`   -> `fadd` (after `i8->f32`) `20 + 22.0 == 42.0` — the
//      HETEROGENEOUS pair key, through the `+` GLYPH itself (the qualified-call
//      form is `int_float_add`; this is the first glyph-level proof).
//
// All ten true -> exit 42; each failure a distinct code (1..10). Gated by
// `ck_driver/tests/operator_leaves_run.rs` (asserts freestanding).

mod Main

fn main() -> Int {
  let sa: i32 = -7;
  let sb: i32 = 2;
  let sdivq = sa / sb;

  let ua: u32 = 4000000000;
  let ub: u32 = 2;
  let udivq = ua / ub;

  let sremr = sa % sb;

  let uc: u32 = 4000000000;
  let ud: u32 = 3;
  let uremr = uc % ud;

  let sltR = sa < sb;

  let ue: u32 = 4000000000;
  let uf: u32 = 10;
  let ultR = ue < uf;

  let sha: i32 = -8;
  let shn: i32 = 1;
  let sshrR = sha >> shn;

  let uha: u32 = 2147483648;
  let uhn: u32 = 1;
  let ushrR = uha >> uhn;

  let xa: i32 = 12;
  let xb: i32 = 10;
  let bxorR = xa ^ xb;

  let ha: i8 = 20;
  let hb: f32 = 22.0;
  let heteroSum = ha + hb;

  match sdivq == -3::i32 {
    true -> match udivq == 2000000000::u32 {
      true -> match sremr == -1::i32 {
        true -> match uremr == 1::u32 {
          true -> match sltR == true {
            true -> match ultR == false {
              true -> match sshrR == -4::i32 {
                true -> match ushrR == 1073741824::u32 {
                  true -> match bxorR == 6::i32 {
                    true -> match heteroSum == 42.0::f32 {
                      true -> 42
                      false -> 10
                    }
                    false -> 9
                  }
                  false -> 8
                }
                false -> 7
              }
              false -> 6
            }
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
