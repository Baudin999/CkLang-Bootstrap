// u8_fn_cross — the B2 stone (plan_values.md §3b/§10 Phase B): a NARROW INTEGER
// crosses a user-`fn` boundary as its REAL Cranelift width — both as a param and
// as a return — byte-exact. A `u8`/`i8` is one genuine `I8` machine word, a `u16`
// one `I16`; there is NO i64 flatten (a width that is a mere label on an i64 —
// the cheat this slice rejects). The crossing rides TWO generic pieces: the ONE
// value-level coercion (`plan_values_02.md` §1.3 — a literal keeps its intrinsic
// `Int` const and the coercion turbofish wraps it in the single `ScalarConvert`,
// which Cranelift constant-folds to a genuine `I16` `iconst`) and the ONE
// generic scalar ABI (the leaf repr selects the param/return Cranelift type for
// int AND float alike) — no floor leaf, no `match type_name`.
//
// How a narrow VALUE is sourced (§1b — the coercion turbofish, either operand):
// a `u16` from a LITERAL (`100::<u16>` — the node types `u16`, the const folds
// to a genuine `I16`), and a byte from an integer LOCAL (`a::<u8>` — a genuine
// `ireduce` to `I8`). Both then cross the boundary as their real width via the
// one generic scalar ABI.
//
// The proof chain (a full-width `==` in a `match`, since exit-code arithmetic
// truncates to 8 bits). Each check compares a crossed result against an
// INDEPENDENTLY-sourced expected value, so mutating one source flips exactly one
// check (a distinct non-42 exit) — the gate is discriminating:
//
//   1. u8 round-trip  `id(bu) == ru`  — `fn id(x: u8) -> u8 { x }` passes a byte
//      IN as `I8` and returns it OUT unchanged (`bu`/`ru` are two independent
//      `21::u8` narrowings; mutate `a` -> `r != ru` -> exit 1).
//   2. u8 arithmetic  `dbl(bu) == du`  — `fn dbl(x: u8) -> u8 { x + x }` runs a
//      native `I8 iadd` on the param (21 + 21 = 42, fits a byte) and the `I8`
//      result crosses back (mutate `de` -> exit 2).
//   3. u16 literal-pin crossing  `id16(100::<u16>) == 100::<u16>` — a `u16` literal
//      const (`I16`) crosses in and back, proving the width-carrying const beyond
//      the byte (mutate the argument -> exit 3).
//   4. i8 (signed) crossing  `id8s(nu) == nue` — `fn id8s(x: i8) -> i8 { x }`
//      crosses a signed byte, proving signedness rides the same rule (mutate `n`
//      -> exit 4).
//
// All four true -> exit 42. Gated by `ck_driver/tests/u8_fn_cross_run.rs`
// (asserts freestanding).

mod Main

fn id(x: u8) -> u8 { x }

fn dbl(x: u8) -> u8 { x + x }

fn id16(x: u16) -> u16 { x }

fn id8s(x: i8) -> i8 { x }

fn main() -> Int {
  let a = 21;
  let bu = a::<u8>;
  let re = 21;
  let ru = re::<u8>;
  let de = 42;
  let du = de::<u8>;
  let n = 20;
  let nu = n::<i8>;
  let ne = 20;
  let nue = ne::<i8>;
  let r = id(bu);
  let d = dbl(bu);
  let w = id16(100::<u16>);
  let s = id8s(nu);
  match r == ru {
    true -> match d == du {
      true -> match w == 100::<u16> {
        true -> match s == nue {
          true -> 42
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
