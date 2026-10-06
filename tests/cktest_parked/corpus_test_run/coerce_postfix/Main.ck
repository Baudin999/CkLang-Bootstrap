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
// The three checks, each failing to its own exit code:
//
//   1. NARROW on parenthesized arithmetic  `nback == 200` — `(120 + 80) = 200`,
//      then `::u8` narrows to a byte (`ireduce`), `nback` widens it back to
//      200 (exit 1 on failure).
//   2. STRICT-IN feed  `sback == 200` — `(120 + 80)::usize` (Int -> usize, an
//      identity retype, both 64-bit) is passed to `take(n: usize)` at the call
//      site — the §1a strict-in surface `foo(x::T)`. A widen back to `Int`
//      round-trips to 200; a wrong retype breaks it (exit 2).
//   3. NARROW on a call result  `cback == 200` — `src()::u8` narrows the
//      returned `200` to a byte; widened back it is 200 (exit 3 on failure).
//
// Since V5 a run-time narrow refuses a value the target does not hold: this
// app once narrowed 511 to its low byte, 255, and that now raises
// `IntegerBound::Overflow` (cell `a_run_time_narrowing_past_the_byte_raises`).
// What it pins is the surface: every receiver shape reaches the one entry.
//
// Checks 1-3 all TRUE -> exit 42; each failure a distinct non-42 code.
// Gated by `ck_driver/tests/coerce_postfix_run.rs`.
//
// Every narrowed value stays a scalar SSA local and is widened back to `Int`
// before it would cross a `fn` boundary (B2 — no narrow int crosses a boundary);
// `take` receives a `usize` (a full 64-bit word), which does cross.

mod Main

fn take(n: usize) -> usize { n }

fn src() -> Int { 200 }

fn main() -> Int {
  let a = 120;
  let b = 80;
  let n = (a + b)::u8;
  let nback = n::Int;
  let s = take((a + b)::usize);
  let sback = s::Int;
  let c = src()::u8;
  let cback = c::Int;
  match nback == 200 {
    true -> match sback == 200 {
      true -> match cback == 200 {
        true -> 42
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
