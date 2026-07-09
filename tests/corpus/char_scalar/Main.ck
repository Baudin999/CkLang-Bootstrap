// char_scalar — the B3 stone (plan_values.md §3c/§10 Phase B): `Char` becomes
// the THIRD scalar family (beside the `f*` floats and the integers), real
// end-to-end across a `fn` boundary, riding the ONE generic scalar tier B0/B1/B2b
// built — no per-type arm, no new floor leaf, the ISA row-set stays 23.
//
// OWNER PIN (2026-07-09): `Char` is a DISTINCT PRIMITIVE, not sugar for `u32`.
// `'A' : Char` is NOT `65 : u32`. So: Char offers `==`/`Ord` (unsigned over the
// code point) but NO arithmetic, and `Char↔u32`/`Int` conversion is EXPLICIT via
// the value turbofish — never implicit. A code point is one 4-byte `I32` word.
//
// The proof chain (a full-width `==` in a `match`, each check against an
// independently-sourced expected value, so mutating one char operand flips a
// DISTINCT non-42 exit — the gate discriminates):
//
//   1. Char equality       `a == za`         — two independent `'A'` literals
//      (code point 65) compare equal via a `Char`-tagged `icmp eq`.
//   2. Ord over code points `a < b`           — `'A'` (65) `< 'B'` (66) is an
//      UNSIGNED `icmp` over the code-point word (Char is unsigned for `Ord`).
//   3. explicit Char→u32    `a::<u32> == e`   — `'A'::<u32>` is a REPR-IDENTITY
//      conversion (Char and u32 share the `I32` repr): the code point 65 as a
//      genuine `u32`, compared against an independent `65::<u32>`.
//   4. u32→Char round-trip  `round == za`     — `65::<u32>` then `::<Char>` round
//      -trips the code point back to `'A'` (identity out, identity back).
//   5. Char crosses a `fn`  `crossed == za`   — `fn id(c: Char) -> Char { c }`
//      passes a Char IN (param) and returns it OUT (return), byte-exact as one
//      4-byte `I32` word (the one generic scalar ABI).
//   6. a `fn` RETURNS a Char `ret == b`       — `fn pick() -> Char { 'B' }`
//      returns a Char literal across the boundary.
//
// All six true -> exit 42; each failure a distinct code (1..6). Gated by
// `ck_driver/tests/char_scalar_run.rs` (asserts freestanding).

mod Main

fn id(c: Char) -> Char { c }

fn pick() -> Char { 'B' }

fn main() -> Int {
  let a = 'A';
  let b = 'B';
  let za = 'A';
  let e = 65::<u32>;
  let u = 65::<u32>;
  let round = u::<Char>;
  let crossed = id('A');
  let ret = pick();
  match a == za {
    true -> match a < b {
      true -> match a::<u32> == e {
        true -> match round == za {
          true -> match crossed == za {
            true -> match ret == b {
              true -> 42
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
