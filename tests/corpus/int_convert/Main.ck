// int_convert — the B1 integer WIDTH-CONVERSION stone (plan_values.md §3b/§10
// Phase B, the integer family's Conversion rung): the value turbofish
// `expr::<T>` — the universal pin applied to a value — converts an integer
// value from its source width to a different target width, riding the SAME
// generic `ScalarConvert` node the float family uses (A4). A narrow (`Int ->
// u8`) is Cranelift's native `ireduce`, a widen a `sextend` (signed source) or
// `uextend` (unsigned source), each a single instruction at the PRIMITIVE-OP
// tier — NOT a floor leaf, so the ISA row-set does NOT grow. Selection is
// TYPE-DIRECTED (the source width/signedness vs the pinned target), never a
// `match type_name`. The pin uses the canonical LOWERCASE scalar spelling
// (`::<u8>` / `::<i8>`; A4c).
//
// This gate cannot pass TRIVIALLY — a no-op (identity) conversion breaks it:
//
//   1. TRUNCATION is real  `c == 255`  — `a = 511`, `b = a::<u8>` narrows to a
//      byte (`ireduce`; 511 & 0xFF = 255), `c = b::<Int>` widens it back. A
//      genuine narrow makes `c` = 255; an identity fold (no `ireduce`) would
//      keep `c` = 511 and this is FALSE — the exit is 1, not 42. This is the
//      load-bearing check that the conversion actually runs.
//   2. ZERO-extend  `su == 255`  — the byte `0xFF` reached as UNSIGNED: `u =
//      255`, `ub = u::<u8>` (the byte 0xFF), `su = ub::<Int>` widens via
//      `uextend` to 255. A wrong `sextend` here would smear 0xFF to -1, so
//      `su == 255` is FALSE (exit 2).
//   3. SIGN-extend  `ss + 1 == 0`  — the SAME byte `0xFF` reached as SIGNED:
//      `s = 255`, `sb = s::<i8>` narrows to the signed byte 0xFF (i8 = -1),
//      `ss = sb::<Int>` widens via `sextend` to -1, so `ss + 1 == 0` is TRUE. A
//      wrong `uextend` here would give 255, and `255 + 1 == 0` is FALSE (exit
//      3). Checks 2 and 3 start from the identical 0xFF byte and diverge only on
//      the extend op — 255 (unsigned) vs -1 (signed) — so ONE extend cannot
//      satisfy both; the zero-vs-sign extend is proven distinct.
//   4. IDENTITY fold  `idp == 9`  — `idv = 9`, `idp = idv::<Int>` pins the same
//      width: a same-repr pin is a pure type change (no machine op), folded to
//      the bare reference, so `idp` round-trips unchanged to 9.
//
// Checks 1-4 all TRUE -> exit 42; each failure a distinct non-42 code. Mutating
// any operand (e.g. `511` -> `200`, which fits a byte) changes the exit code.
// Gated by `ck_driver/tests/int_convert_run.rs`.
//
// Widths are MANIFEST via the literal default (`Int`) + the turbofish pin, so
// no `let` type annotation is needed — every value stays a scalar SSA local and
// the widened results return as `Int` (no narrow int crosses the fn boundary,
// which is B2).

mod Main

fn main() -> Int {
  let a = 511;
  let b = a::<u8>;
  let c = b::<Int>;
  let u = 255;
  let ub = u::<u8>;
  let su = ub::<Int>;
  let s = 255;
  let sb = s::<i8>;
  let ss = sb::<Int>;
  let idv = 9;
  let idp = idv::<Int>;
  match c == 255 {
    true -> match su == 255 {
      true -> match ss + 1 == 0 {
        true -> match idp == 9 {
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
