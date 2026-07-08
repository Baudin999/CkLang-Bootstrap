// float_narrow — the A4b stone: `f8` and `f16` are REAL, first-class manifest
// types (`f8 is not f16 is not f32 is not f64`) over a LOWERED `f32` repr
// (plan_values.md §3a/§10 A4b). There is no IEEE-8 machine type and an f16
// arithmetic/conversion would otherwise need soft-float libcalls (`__truncsfhf2`
// &c.) a freestanding binary cannot link — so the narrow widths lower to native
// `f32` (SSE): `ValueRepr::Float(F8)`/`Float(F16)` map to Cranelift `F32`, and
// f8/f16 literals + arithmetic ride the SAME native `fadd`/…/`fcmp` the f32 path
// emits. NO new op kind, NO floor leaf — the ISA row-set stays 23. Memory
// efficiency is explicitly NOT a goal: an f8/f16 occupies a full f32 (4-byte)
// slot.
//
// Conversion is the value turbofish `expr::<T>` (A4's universal pin): f8↔f16↔f32
// share the f32 repr, so those pins are REPR-IDENTITY — a pure type change, NO
// machine op emitted; only f8/f16/f32 ↔ f64 emit `fdemote`/`fpromote`.
//
// The proof chain. Every operand is an EXACTLY-representable dyadic float (2.0,
// 1.5, 0.5, 0.25, 4.0 — exact in both f32 and f64), so every `==` is
// bit-deterministic and every round-trip bit-exact:
//
//   1. F8  arithmetic:  2.0F8 + 2.0F8 == 4.0F8   proves f8 `fadd` (native f32).
//   2. F16 arithmetic:  1.5F16 + 0.5F16 == 2.0F16 proves f16 `fadd` (native f32).
//   3. F8  -> F64 widen (a8::<F64>) == 3.0        proves `fpromote` FROM f8.
//   4. F16 -> F64 widen (a16::<F64>) == 0.5       proves `fpromote` FROM f16.
//   5. F64 -> F8 narrow (d::<F8>) == 4.0F8        proves `fdemote` TO f8.
//   6. F64 -> F16 narrow (e::<F16>) == 0.25F16    proves `fdemote` TO f16.
//
// All six true -> exit 42; each failure a DISTINCT non-42 code, so a broken op,
// a smeared word, or a wrong direction breaks a different check. Widths are
// MANIFEST via the literal default (`2.0` is F64) + the universal turbofish pin
// (`2.0::<F8>` is F8 — the same `::<T>` spelling `u8_roundtrip` pins `::<U8>`
// with), so no `let` type annotation is needed. Gated by
// `ck_driver/tests/float_narrow_run.rs` (asserts freestanding — NO soft-float
// symbol in the binary).

mod Main

fn main() -> Int {
  let s8 = 2.0::<F8> + 2.0::<F8>;
  let s16 = 1.5::<F16> + 0.5::<F16>;
  let a8 = 3.0::<F8>;
  let w8 = a8::<F64>;
  let a16 = 0.5::<F16>;
  let w16 = a16::<F64>;
  let d = 4.0;
  let n8 = d::<F8>;
  let e = 0.25;
  let n16 = e::<F16>;
  match s8 == 4.0::<F8> {
    true -> match s16 == 2.0::<F16> {
      true -> match w8 == 3.0 {
        true -> match w16 == 0.5 {
          true -> match n8 == 4.0::<F8> {
            true -> match n16 == 0.25::<F16> {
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
