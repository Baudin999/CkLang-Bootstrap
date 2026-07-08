// float_fn_cross — the A5a stone (plan_values.md §10, split A5): a FLOAT crosses
// a user-`fn` boundary as a single SCALAR WORD — both as a param and as a return
// — byte-exact. A float is ONE machine word (f64 = 8 bytes; f8/f16/f32 share the
// lowered 4-byte f32 repr, A4b), so a float param/return is a single-word
// crossing — NOT the multi-word POD case (that is A6). The return-repr allow-set
// the driver checks (`Unit`/`Int`/floor handle/union) gains the float scalar
// word; the param/return ABI mirrors `Int`'s single-word crossing, type-directed
// on the float width through the one repr law — never a floor leaf (the ISA
// row-set stays 23), never a `match type_name`.
//
// The proof chain (mirrors float_arith: a full-width `==` in a `match`, not exit
// arithmetic which truncates to 8 bits). Every operand is an EXACTLY-representable
// dyadic float, so each `==` is bit-deterministic:
//
//   1. identity round-trip  `id(a) == 2.5`   — `fn id(x: f64) -> f64 { x }` passes
//      a f64 param IN and returns it OUT unchanged (the pure single-word crossing).
//   2. arithmetic on a param `dbl(a) == 5.0`  — `fn dbl(x: f64) -> f64 { x + x }`:
//      the param's DECLARED width drives the `x + x` fold to the native `fadd`
//      (A3's tier), and the f64 result crosses back byte-exact (2.5 + 2.5 = 5.0).
//   3. narrow (f32) crossing `dblf32(1.25::<f32>) == 2.5::<f32>` — a f32 param
//      passes in (the lowered 4-byte repr), `x + x` folds to the f32 `fadd`, and
//      the f32 result crosses back (1.25 + 1.25 = 2.5, exact in f32); proves the
//      NARROW repr crosses too, via the lowercase value turbofish pin (A4c).
//
// All three true -> exit 42; each failure a DISTINCT non-42 code, so a wrong
// value or a dropped conversion breaks a different check. Widths are MANIFEST via
// the param type annotation (`x: f64` / `x: f32`) + the literal default + the
// turbofish pin (`1.25::<f32>`); no run-path `let` type annotation is needed (an
// annotated `let` is a separate pre-existing codegen gap). Gated by
// `ck_driver/tests/float_fn_cross_run.rs` (asserts freestanding).

mod Main

fn id(x: f64) -> f64 { x }

fn dbl(x: f64) -> f64 { x + x }

fn dblf32(x: f32) -> f32 { x + x }

fn main() -> Int {
  let a = 2.5;
  let r = id(a);
  let d = dbl(a);
  let f = dblf32(1.25::<f32>);
  match r == 2.5 {
    true -> match d == 5.0 {
      true -> match f == 2.5::<f32> {
        true -> 42
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
