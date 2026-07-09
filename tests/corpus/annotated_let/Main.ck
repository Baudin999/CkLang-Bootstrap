// annotated_let — the B4b stone (plan_values.md §4/§10 Phase B): a type
// ANNOTATION on a `let` is a DEFINITION (owner 2026-07-09 — annotation is a
// definition, the turbofish `::<T>` is a conversion). The idiomatic
// `let x: u8 = 1` now DEFINES a `u8` binding and runs end-to-end: the annotation
// PINS the initializer literal to its scalar family exactly as the value
// turbofish would (`let x: u8 = 1` ≡ `let x = 1::<u8>`), so the literal lowers as
// a genuine narrow const and crosses/compares at its REAL width. No new node, no
// per-type arm, no floor leaf — a pure checker-side pin over the ONE generic
// scalar tier B0..B4 built; the ISA row-set stays 23.
//
// This corpus uses ONLY the annotated definition form — NO turbofish anywhere —
// so a green exit 42 proves the ANNOTATION does the pinning (not `::<T>`).
// Synthesis-only is preserved: the annotation pins ONLY the direct initializer
// literal, never a sub-expression.
//
// The proof chain (a full-width `==` in a `match`, each check against an
// INDEPENDENTLY-defined expected value, so mutating one operand flips a DISTINCT
// non-42 exit — the gate discriminates):
//
//   1. u8 definition   `x == x2`        — two independent `let _: u8 = 1` compare
//      equal via a `u8`-tagged `icmp eq` over the 1-byte word.
//   2. i16 definition  `n == n2`        — `let _: i16 = 300`; 300 exceeds a byte,
//      so it can only round-trip at ≥ 2 bytes (a genuine `I16` const, not a
//      byte-truncated one).
//   3. u32 definition  `w == w2`        — `let _: u32 = 70000`; 70000 exceeds a
//      `u16`, so it can only round-trip at ≥ 4 bytes (a genuine `I32` const).
//   4. Char definition `c == c2`        — `let _: Char = 'a'`; the annotation
//      confirms the natural Char literal type; `icmp eq` over the code point.
//   5. Bool definition `flag == flag2`  — `let _: Bool = true`; a `Bool`-tagged
//      `icmp eq` over the 1-byte truth word.
//   6. annotated u32 crosses a `fn`  `crossed == w2` — `fn id32(v: u32) -> u32`
//      takes the ANNOTATED `u32` `w` IN (param) and returns it OUT (return),
//      byte-exact as one 4-byte `I32` word (the one generic scalar ABI). A
//      failed pin would make `w` an `Int` — not assignable to a `u32` param — so
//      this crossing forces the definition to have genuinely pinned `w` to `u32`.
//
// All six true -> exit 42; each failure a distinct code (1..6). Gated by
// `ck_driver/tests/annotated_let_run.rs` (asserts freestanding).

mod Main

fn id32(v: u32) -> u32 { v }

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
  match x == x2 {
    true -> match n == n2 {
      true -> match w == w2 {
        true -> match c == c2 {
          true -> match flag == flag2 {
            true -> match crossed == w2 {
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
