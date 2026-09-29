// byte_ops — the `byte` leaf's coherence-row stone: `byte` (Floor.ck's `{ size: 8,
// signed: false, float: false }` leaf, DISTINCT from `u8` though it shares the same
// machine word) was declared but INERT — zero trait impls, zero corpus usage, so no
// program could ever use it (primitives-slice audit finding). This exercises every
// row the u8-mirrored roster now gives it, through REAL OPERATOR SYNTAX (never a
// direct `Floor::` call — the operator desugars to the trait, the trait names the
// leaf, exactly like every other scalar): `+ - * / % -(unary) == != < <= > >= & | ^
// ~(unary) << >>`.
//
// `a = 12::byte`, `b = 5::byte` — chosen so every op has a NON-trivial, discriminating
// result (no identity, no zero, no accidental symmetry):
//
//   1.  a + b  == 17    (Add,  Floor::iadd)
//   2.  a - b  == 7     (Sub,  Floor::isub)
//   3.  a * b  == 60    (Mul,  Floor::imul)
//   4.  a / b  == 2     (Div,  Floor::udiv — unsigned)
//   5.  a % b  == 2     (Rem,  Floor::urem — unsigned)
//   6.  -z     == 0     (Neg,  Floor::ineg — `z = 0::byte`: an unsigned negation has an
//                        answer only at 0, so `-a` raises `IntegerBound::Overflow`, V5)
//   7.  a == a          (Equals::equals)
//   8.  a != b          (Equals::not_equals)
//   9.  b < a           (Ord::lt  — unsigned Floor::ult)
//  10.  a <= a          (Ord::le  — unsigned Floor::ule)
//  11.  a > b           (Ord::gt  — unsigned Floor::ugt)
//  12.  b >= b          (Ord::ge  — unsigned Floor::uge)
//  13.  a & b == 4      (BitAnd, Floor::band  — 0b1100 & 0b0101 = 0b0100)
//  14.  a | b == 13     (BitOr,  Floor::bor   — 0b1100 | 0b0101 = 0b1101)
//  15.  a ^ b == 9      (BitXor, Floor::bxor  — 0b1100 ^ 0b0101 = 0b1001)
//  16.  ~a    == 243    (BitNot, Floor::bnot  — ~0b00001100 = 0b11110011)
//  17.  a << 1 == 24    (Shl,    Floor::ishl)
//  18.  a >> 1 == 6     (Shr,    Floor::ushr  — unsigned logical)
//
// All eighteen TRUE -> exit 42; each failure flips exit to its OWN distinct code
// (1..18), so a broken row (e.g. `byte` silently falling back to a signed leaf, or
// coherence picking the wrong impl) is discriminated, never masked. Gated by
// `ck_driver/tests/byte_ops_run.rs`.

mod Main

fn main() -> Int {
  let a = 12::byte;
  let b = 5::byte;
  let z = 0::byte;
  match (a + b) == 17::byte {
    true -> match (a - b) == 7::byte {
      true -> match (a * b) == 60::byte {
        true -> match (a / b) == 2::byte {
          true -> match (a % b) == 2::byte {
            true -> match (-z) == 0::byte {
              true -> match a == a {
                true -> match a != b {
                  true -> match b < a {
                    true -> match a <= a {
                      true -> match a > b {
                        true -> match b >= b {
                          true -> match (a & b) == 4::byte {
                            true -> match (a | b) == 13::byte {
                              true -> match (a ^ b) == 9::byte {
                                true -> match (~a) == 243::byte {
                                  true -> match (a << 1::byte) == 24::byte {
                                    true -> match (a >> 1::byte) == 6::byte {
                                      true -> 42
                                      false -> 18
                                    }
                                    false -> 17
                                  }
                                  false -> 16
                                }
                                false -> 15
                              }
                              false -> 14
                            }
                            false -> 13
                          }
                          false -> 12
                        }
                        false -> 11
                      }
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
