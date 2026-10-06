// record_fn_cross — the FC-a stone (plan slice 5, first half): a POD `record`
// crosses a user-`fn` boundary BY VALUE, both directions — as its ordered,
// flattened word sequence (`plan_values_02.md` §4/§4a), NOT a frame pointer.
//
//   caller:  Point { x: 2, y: 40 }  — a two-`Int` frame (x@0, y@8)
//   arg ↓    the call site FLATTENS the frame to its field words [2, 40] and
//            passes them; the callee REPACKS them into its OWN fresh frame and
//            binds the base — it owns its copy, never an alias of the caller's;
//   callee:  reads p.y / p.x off its frame, constructs Point { x: p.y, y: p.x }
//            (the swap) in its own frame, and RETURNS it by value — the frame's
//            words [40, 2] cross back as the multi-value return;
//   ret ↑    the caller REPACKS the returned words into its own frame, binds
//            `q`, and projects q.x / q.y off it.
//
// The proof is discriminating: q.x must be the original y (40) and q.y the
// original x (2), so a broken crossing (a dangling frame pointer, a wrong
// offset, a dropped word) flips exactly one check to a distinct non-42 exit.
// A full-width `==` in a `match` sources each expected value independently.
//
// Gated by `ck_driver/tests/record_fn_cross_run.rs` (asserts freestanding).

mod Main

record Point {
  x: Int,
  y: Int,
}

fn swap(p: Point) -> Point {
  Point { x: p.y, y: p.x }
}

fn main() -> Int {
  let p = Point { x: 2, y: 40 };
  let q = swap(p);
  match q.x == 40 {
    true -> match q.y == 2 {
      true -> q.x + q.y
      false -> 2
    }
    false -> 1
  }
}
