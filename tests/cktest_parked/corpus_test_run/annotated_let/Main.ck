// annotated_let — the `let` slot is a coercion surface (plan_values_02.md
// §1.2–§1.5): an annotation is the type of the VARIABLE (the slot), never of
// the initializer. The literal keeps its self-type (`1 : Int`); the binding
// coerces the value into the slot through the ONE value-level coercion — the
// same `ScalarConvert` the coercion turbofish rides — so `let x: u8 = 1`
// defines a genuine 1-byte binding and `let t: u8 = 255` holds the byte's top
// value. A value the compiler KNOWS must fit its slot: `let t: u8 = 258` is
// E0764, refused rather than truncated to 2 (owner ruling 2026-09-29; the
// refusal is the cell `let_slot_refuses_a_known_value_that_does_not_fit`). No
// pin, no per-type arm, no floor leaf, and a runtime source (`let m: u8 = n`)
// is still a genuine runtime `ireduce`, behind the V5 fit guard: a value the
// byte does not hold raises `IntegerBound::Overflow`
// (`a_runtime_list_literal_element_narrows_like_a_scalar_slot`).
//
// This corpus uses ONLY the annotated definition form — NO turbofish anywhere —
// so a green exit 42 proves the SLOT does the coercing (not `::<T>`).
//
// The proof chain (a full-width `==` in a `match`, each check against an
// INDEPENDENTLY-defined expected value, so mutating one operand flips a DISTINCT
// non-42 exit — the gate discriminates):
//
//   1. u8 definition   `x == x2`        — two independent `let _: u8 = 1` compare
//      equal via a `u8`-tagged `icmp eq` over the 1-byte word.
//   2. i16 definition  `n == n2`        — `let _: i16 = 300`; 300 exceeds a byte,
//      so it can only round-trip at ≥ 2 bytes (a genuine `I16` value, not a
//      byte-truncated one).
//   3. u32 definition  `w == w2`        — `let _: u32 = 70000`; 70000 exceeds a
//      `u16`, so it can only round-trip at ≥ 4 bytes (a genuine `I32` value).
//   4. Char definition `c == c2`        — `let _: Char = 'a'`; the annotation
//      matches the literal's self-type; `icmp eq` over the code point.
//   5. Bool definition `flag == flag2`  — `let _: Bool = true`; a `Bool`-tagged
//      `icmp eq` over the 1-byte truth word.
//   6. annotated u32 crosses a `fn`  `crossed == w2` — `fn id32(v: u32) -> u32`
//      takes the u32-slotted `w` IN (param) and returns it OUT (return),
//      byte-exact as one 4-byte `I32` word (the one generic scalar ABI). The
//      boundary itself coerces NOTHING (§1a): `w`'s slot type already equals the
//      param type.
//   7. the byte's TOP value fits  `(t)::Int == 255` — `let t: u8 = 255` is the
//      largest value the slot holds, so it is admitted, and widened back it
//      reads 255. A slot that lost the top bit, or a fit test off by one, flips
//      this check (exit 7).
//   8. runtime coercion  `m == t2` — `let m: u8 = big` narrows a RUNTIME `Int`
//      local (200, crossed through `fn idInt` so no constant remains) via a
//      genuine runtime `ireduce` into the byte slot, which holds it: m = 200
//      (exit 8 on failure). Before V5 this check narrowed 258 to its low byte,
//      2; that value now raises.
//
// All eight true -> exit 42; each failure a distinct code (1..8). Gated by
// `ck_driver/tests/annotated_let_run.rs` (asserts freestanding).

mod Main

fn id32(v: u32) -> u32 { v }

fn idInt(v: Int) -> Int { v }

fn main() -> Int {
  let x: u8 = 1;
  let x2: u8 = 1;
  let n: i16 = 300;
  let n2: i16 = 300;
  let w: u32 = 70000;
  let w2: u32 = 70000;
  let c: Char = 'a';
  let c2: Char = 'a';
  let flag: Bool = true;
  let flag2: Bool = true;
  let crossed = id32(w);
  let t: u8 = 255;
  let t2: u8 = 200;
  let big = idInt(200);
  let m: u8 = big;
  match x == x2 {
    true -> match n == n2 {
      true -> match w == w2 {
        true -> match c == c2 {
          true -> match flag == flag2 {
            true -> match crossed == w2 {
              true -> match (t)::Int == 255 {
                true -> match m == t2 {
                  true -> 42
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
