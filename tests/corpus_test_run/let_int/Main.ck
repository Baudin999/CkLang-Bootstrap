// let_int — the R2a vehicle (stdlib.md §9.5, the run-path `let` slice, value half).
//
// A freestanding `-> Int` `fn main` that binds two integer locals with `let` and
// returns arithmetic through them — the FIRST `let` in a run-path body. `let a`
// binds a scalar slot; `let b = a + 22` is a DEPENDENT let whose initializer
// reads the earlier `a` back out of the local slot map; the tail `b` reads a
// local as the returned value. The value IS the process exit code (the crt
// `_start` forwards `ck_entry`'s `i64` return to `exit_group`), so `exit == 42`
// proves the bindings, the local reads, and the dependent-let arithmetic.
//
// No calls at all, so the body is vacuously freestanding (no libc, no `ck_rt`)
// and lowers through `emit_block_value` (the `-> Int` value walker). Gated by
// `ck_driver/tests/let_int_run.rs`.

mod Main

fn main() -> Int {
  let a = 20;
  let b = a + 22;
  b
}
