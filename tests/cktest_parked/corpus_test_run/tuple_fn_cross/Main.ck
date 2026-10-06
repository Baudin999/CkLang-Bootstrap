// tuple_fn_cross — the S7 tuple-lowering stone: a `(| … |)` tuple VALUE, built
// from a positional literal, crosses a user-`fn` boundary BY VALUE in both
// directions as its ordered, flattened word sequence — the SAME FC-a word-list
// ABI a `record` crosses by (`plan_values_02.md` §4/§4a). A tuple is an unnamed
// record over its ordered components (§2a: labels are naming, layout is
// positional), so `pair`'s `(| a, b |)` lowers to a two-`Int` positional frame
// (word 0 = a, word 1 = b) — exactly Point's `{ x, y }` frame, minus the names.
//
//   pair:   `(| a, b |)`  — the tuple LITERAL lowers to a fresh frame and RETURNS
//           by value; its two words [20, 22] cross back as the multi-value return;
//   ret ↓   `main` REPACKS the returned words into its own frame and binds `p`;
//   arg ↓   `sink(p, …)` FLATTENS `p`'s frame to its component words and passes
//           them; `sink` REPACKS them into its OWN fresh frame and binds the
//           parameter — it owns its copy, never an alias.
//
// What this stone PROVES: a tuple literal lowers (no more `TupleUnsupported`),
// and a tuple value crosses a `fn` boundary as a word-list in both directions —
// the callee's `-> (| … |)` signature emits two return words, the caller unpacks
// them, re-flattens for the param, and the callee repacks; a linked freestanding
// binary runs to exit 42 with no crash. What it does NOT (yet) prove: reading a
// component back out (`p.x`) — tuple field PROJECTION types to `Unknown` at this
// HEAD (`field_access.rs` Opaque arm) and lands with the concurrent slice, so
// the exit value (42) is sourced from a plain scalar (`out`), not from the
// tuple's bytes. A broken crossing here surfaces as a Cranelift signature
// mismatch (compile) or a crash (run), never a silent wrong exit — so exit 42
// gates the ABI's self-consistency end to end.
//
// Gated by `ck_driver/tests/tuple_fn_cross_run.rs` (asserts freestanding).

mod Main

fn pair(a: Int, b: Int) -> (| x: Int, y: Int |) = (| a, b |)

fn sink(t: (| x: Int, y: Int |), out: Int) -> Int = out

fn main() -> Int {
  let p = pair(20, 22);
  sink(p, 42)
}
