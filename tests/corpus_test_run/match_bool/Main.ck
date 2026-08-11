// match_bool — the R2b vehicle (stdlib.md §9.5, the branch primitive, Bool half).
//
// CkLang has NO `if`: branching is `match` only, and `match` parses only in
// value / tail position. This is the Arena.ck tail shape: a `-> Int` `fn main`
// whose body is a `match` on a **Bool scrutinee** produced by a comparison
// (`a > b`), with literal `true` / `false` arms. It proves the whole branch
// chain lowered: comparison → Bool scrutinee → literal-`true`/`false` arms →
// Cranelift `brif` → the merge block param (the match's value) → the exit code.
//
// `a = 1`, `b = 2`, so `a > b` is `false` and the `false` arm is taken; the tail
// `match` is the returned value, and the crt `_start` forwards `ck_entry`'s `i64`
// return to `exit_group`, so `exit == 42` proves the branch selected correctly.
//
// No calls at all, so the body is vacuously freestanding (no libc, no `ck_rt`).
// Gated by `ck_driver/tests/match_bool_run.rs`.

mod Main

fn main() -> Int {
  let a = 1;
  let b = 2;
  match a > b {
    true  -> 1
    false -> 42
  }
}
