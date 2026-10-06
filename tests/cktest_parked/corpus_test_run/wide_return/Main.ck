// wide_return — the return-area stone: a `fn` RETURNS a POD `record` whose
// flattened word sequence is WIDER than the SysV register-return budget (five
// `Int` words > 2), so it can never ride back in `rax:rdx`. The by-value ABI's
// return-area convention carries it: the caller stack-allocates a result frame
// and passes its pointer as a hidden leading argument; the callee stores the
// five field words through that pointer instead of returning them; the caller
// binds the same frame as the returned record. No frame pointer of the callee's
// own crosses — the words land in the caller's frame, chosen by WORD COUNT
// (shape), never a type name.
//
//   build(2) constructs Five { a: 3, b: 5, c: 7, d: 11, e: 16 } — five distinct
//   `Int` words at offsets 0,8,16,24,32 — and returns it by value through the
//   return area; main projects every field off its own frame and sums them:
//   3 + 5 + 7 + 11 + 16 = 42.
//
// Discriminating: the five values are distinct and the first/last are checked
// explicitly before the sum, so a dropped word, a truncated return area, or a
// mis-offset store flips the exit off 42 (a and e bracket the frame — the two
// words most likely lost if the return area is under-sized or mis-based).
//
// Gated by `ck_driver/tests/wide_return_run.rs` (asserts freestanding).

mod Main

record Five {
  a: Int,
  b: Int,
  c: Int,
  d: Int,
  e: Int,
}

// A five-word by-value return: the flattened [a,b,c,d,e] exceeds the 2-register
// return budget, so `build` returns through the caller's return area.
fn build(base: Int) -> Five {
  Five { a: base + 1, b: base + 3, c: base + 5, d: base + 9, e: base + 14 }
}

fn main() -> Int {
  let f = build(2);
  match f.a == 3 {
    true -> match f.e == 16 {
      true -> ((((f.a + f.b) + f.c) + f.d) + f.e)
      false -> 2
    }
    false -> 1
  }
}
