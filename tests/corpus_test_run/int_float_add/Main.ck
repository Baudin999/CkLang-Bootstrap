// int_float_add — the ruled int→float law (debt #33): the two heterogeneous
// delegating `Add` impls (`Add<i8, f32, f32>` + the `Add<f32, i8, f32>` mirror)
// reshape their narrow `i8` operand to `f32` through the EXPLICIT
// `Convert<i8, f32>` trait call — cross-class `::T` coercion stays REFUSED
// (values_02 §3) — which bottoms out in the pure 1:1 `Floor::fcvt_from_sint`
// leaf (target `To` first). Both impls are dispatched by the §1b bare-angle
// qualified trait-call surface.
//
// The conversion is discriminating: `20::i8` must become EXACTLY `20.0::f32`, so
// `20 + 22.0 == 42.0` in both operand orders. A broken `fcvt_from_sint` (a bit
// reinterpret, a wrong target width) would make either sum diverge from 42.0 and
// flip the exit code off 42.
//
// Exit 42 iff both delegating impls dispatched, both `i8→f32` conversions ran
// exactly, and both f32 sums equal 42.0. Resolves against the LIVE freestanding
// stdlib (tests/corpus/stdlib). Gated by `ck_driver/tests/int_float_add_run.rs`.

mod Main

fn main() -> Int {
  let s1 = Add<i8, f32, f32>::add(20::i8, 22.0::f32);
  let s2 = Add<f32, i8, f32>::add(20.0::f32, 22::i8);
  match s1 == 42.0::f32 {
    true -> match s2 == 42.0::f32 {
      true -> 42
      false -> 2
    }
    false -> 1
  }
}
