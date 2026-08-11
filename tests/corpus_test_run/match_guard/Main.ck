// match_guard — the R2d vehicle (stdlib.md §9.5), `when` guard fall-through.
//
// A `pattern when <bool> -> body` arm evaluates its guard AFTER the pattern
// matches; a `false` guard **falls through to the next arm** (not to the merge).
// A guarded arm never counts toward exhaustiveness (TY7), so a following
// unguarded cover always exists — here the `_` residual. The binder `x` is in
// scope inside the guard (`x > 10`), bound to the scrutinee's word.
//
// `classify` proves BOTH guard branches:
//   - classify(20): the binder arm matches, guard `20 > 10` is TRUE  -> 1;
//   - classify(5):  the binder arm matches, guard `5 > 10`  is FALSE -> falls
//                   through to `_` -> 42.
//
// `main` returns `classify(20) + classify(5)` = `1 + 42` = **43** — a single
// exit code that is 43 only if the guard-TRUE path yielded 1 AND the guard-FALSE
// fall-through yielded 42 (any other branch selection gives a different sum).
// The crt forwards `ck_entry`'s `i64` return to `exit_group`.
//
// No calls to intrinsics, so the body is vacuously freestanding (no libc, no
// `ck_rt`). Gated by `ck_driver/tests/match_guard_run.rs`.

mod Main

fn classify(n: Int) -> Int {
  match n {
    x when x > 10 -> 1
    _ -> 42
  }
}

fn main() -> Int {
  classify(20) + classify(5)
}
