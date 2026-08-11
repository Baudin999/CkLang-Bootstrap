// match_int — the R2b vehicle (stdlib.md §9.5, the branch primitive, Int half).
//
// The integer-dispatch companion to match_bool: a `-> Int` `fn main` binds an
// integer local `n` with `let` (R2a), then a tail `match` on that scalar
// scrutinee dispatches on int-literal arms with a wildcard catch-all. It proves
// the int-literal arms (`icmp eq` scrutinee vs each constant), the `_` residual
// (an unconditional branch when no literal matched), and the merge value.
//
// `n = 1`, so the `1 -> 42` arm is taken (not `0`, not the `_` fallback); the
// tail `match` is the returned value and the crt forwards `ck_entry`'s `i64`
// return to `exit_group`, so `exit == 42` proves the second arm was selected.
//
// No calls at all, so the body is vacuously freestanding (no libc, no `ck_rt`).
// Gated by `ck_driver/tests/match_int_run.rs`.

mod Main

fn validate(n:Int) -> Int {
  match n {
    0 -> 100
    1 -> 42
    _ -> 7
  }
}

fn main() -> Int {
  let n = 1;
  let m = validate(n);
  m
}
