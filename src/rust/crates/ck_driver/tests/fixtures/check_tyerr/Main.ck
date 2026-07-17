// check_tyerr — the F5a check-path fixture. A `-> Int` main whose body is a
// `String` literal: name-resolution CLEAN (the literal resolves fine), but a
// return-surface TYPE error (E0722). It exists to prove `ckc check` runs the
// type checker — `ck_driver::app::closure_check_diagnostics` surfaces the
// E0722, while the resolution-only `closure_diagnostics` (the corpus reconcile
// path) reports it clean. Never run; asserted by `tests/check.rs`.

mod Main

fn main() -> Int {
  "not an int"
}
