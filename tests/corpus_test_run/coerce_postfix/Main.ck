// coerce_postfix — the §1b POSTFIX coercion stone (`plan_values_02.md` §1b):
// the letter-led `<value>::Type` coercion surface folded onto a general postfix
// receiver — a parenthesized arithmetic expression `(a + b)::T` and a call
// result `src()::T` — NOT just a bare local (`x::T`, the path surface) or a
// literal (`8::T`). The postfix `::` arm wraps any completed postfix expression
// (`CoercionExpr`), the checker types the node at the target (§1.4), and the
// Floor pass rides the SAME one `coerce` entry every surface uses — a scalar
// narrow is a single `ireduce`, an identity retype (`Int -> usize`, both 64-bit)
// a zero-instruction no-op. No new floor leaf, no per-receiver arm.
//
// This gate cannot pass TRIVIALLY — a no-op (identity) narrow breaks check (1):
//
//   1. NARROW on parenthesized arithmetic  `nback == 255` — `(300 + 211) = 511`,
//      then `::u8` narrows to a byte (`ireduce`; 511 & 0xFF = 255), `nback`
//      widens it back. A genuine narrow makes `nback` = 255; an identity fold
//      (no `ireduce`) keeps 511 and this is FALSE — exit 1. This is the
//      load-bearing proof the postfix coercion actually converts.
//   2. STRICT-IN feed  `sback == 511` — `(300 + 211)::usize` (Int -> usize, an
//      identity retype, both 64-bit) is passed to `take(n: usize)` at the call
//      site — the §1a strict-in surface `foo(x::T)`. A widen back to `Int`
//      round-trips to 511; a wrong retype breaks it (exit 2).
//   3. NARROW on a call result  `cback == 255` — `src()::u8` narrows the
//      returned `511` to the byte `255`; widened back it is 255 (exit 3 on
//      failure).
//
// Checks 1-3 all TRUE -> exit 42; each failure a distinct non-42 code. Mutating
// any operand (e.g. `511` -> `200`, which fits a byte) changes the exit code.
// Gated by `ck_driver/tests/coerce_postfix_run.rs`.
//
// Every narrowed value stays a scalar SSA local and is widened back to `Int`
// before it would cross a `fn` boundary (B2 — no narrow int crosses a boundary);
// `take` receives a `usize` (a full 64-bit word), which does cross.

mod Main

fn take(n: usize) -> usize { n }

fn src() -> Int { 511 }

fn main() -> Int {
  let a = 300;
  let b = 211;
  let n = (a + b)::u8;
  let nback = n::Int;
  let s = take((a + b)::usize);
  let sback = s::Int;
  let c = src()::u8;
  let cback = c::Int;
  match nback == 255 {
    true -> match sback == 511 {
      true -> match cback == 255 {
        true -> 42
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
