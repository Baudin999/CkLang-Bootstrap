// bit_scalar — the B5 stone (plan_values.md §2/§10 Phase B): `bit` becomes a
// first-class scalar VALUE TYPE. A `bit` is a value ∈ {0, 1} — a DISTINCT
// primitive that shares `Bool`'s one-word `I8` repr but is a different type,
// distinguished statically (owner 2026-07-09: "a bool is a bit with different
// arithmetic" — same repr, a different operation set). It rides the ONE generic
// scalar tier as the `bit` leaf's size-1 repr over the 1-byte `I8` word, and
// crosses a `fn` boundary byte-exact — no per-type arm, no new floor leaf, the
// ISA row-set unchanged. `bit` has `==`/`!=` (an unsigned `icmp` over the word)
// and NO arithmetic; bitwise `& | ^ ~ << >>` are the bitwise slice's concern.
//
// A `bit` value is reached through BOTH coercion surfaces (plan_values_02.md
// §1a — the two places a target type is written), both proven here:
//   - the `let` SLOT:            `let one: bit = 1` — the binding coerces.
//   - the coercion turbofish:    `let one2 = 1::<bit>` — coerces inline.
//
// The proof chain (a full-width `==`/`!=` in a `match`, each check against an
// independently-sourced value, so mutating one operand flips a DISTINCT non-42
// exit — the gate discriminates):
//
//   1. bit equality        `one == one2`   — an annotated `1` vs a turbofish `1`
//      compare equal via a `Bit`-tagged `icmp eq` over the 1-byte word.
//   2. bit equality (zero) `zero == zero2` — an annotated `0` vs a turbofish `0`.
//   3. bit inequality      `one != zero`   — `1 != 0` is a `Bit`-tagged `icmp ne`.
//   4. bit crosses a `fn`  `crossed == one` — `fn id(b: bit) -> bit { b }` passes
//      a bit IN (param) and returns it OUT (return), byte-exact as one `I8` word.
//   5. a `fn` RETURNS a bit `retHi == one`  — `fn hi() -> bit { 1::<bit> }`.
//   6. a `fn` RETURNS a bit `retLo == zero` — `fn lo() -> bit { 0::<bit> }`.
//
// All six true -> exit 42; each failure a distinct code (1..6). Gated by
// `ck_driver/tests/bit_scalar_run.rs` (asserts freestanding).

mod Main

fn id(b: bit) -> bit { b }

fn hi() -> bit { 1::<bit> }

fn lo() -> bit { 0::<bit> }

fn main() -> Int {
  let one: bit = 1;
  let one2 = 1::<bit>;
  let zero: bit = 0;
  let zero2 = 0::<bit>;
  let crossed = id(1::<bit>);
  let retHi = hi();
  let retLo = lo();
  match one == one2 {
    true -> match zero == zero2 {
      true -> match one != zero {
        true -> match crossed == one {
          true -> match retHi == one {
            true -> match retLo == zero {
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
