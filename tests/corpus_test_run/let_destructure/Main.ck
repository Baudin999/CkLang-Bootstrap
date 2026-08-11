// let_destructure — the R2c-cg vehicle (stdlib.md §9.5, runtime record
// destructuring). A freestanding `-> Int` `fn main` binds a record's fields with
// an irrefutable destructuring `let`, then returns arithmetic through the two
// binders. `let Point { x, y } = Point { x: 20, y: 22 }` projects each field out
// of the inline record's frame (the P2.2 static layout) into its pun binder's
// local; the tail `x + y` reads both back. The value IS the process exit code, so
// `exit == 42` proves the destructure bound `x` and `y` to the right field
// offsets and that they read back in arithmetic.
//
// No calls at all, so the body is vacuously freestanding (no libc, no `ck_rt`)
// and lowers through `emit_block_value`. Gated by
// `ck_driver/tests/let_destructure_run.rs`.

mod Main

record Point { x: Int, y: Int }

fn main() -> Int {
  let Point { x, y } = Point { x: 20, y: 22 };
  x + y
}
